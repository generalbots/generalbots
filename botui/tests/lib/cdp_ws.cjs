"use strict";

/*
 * Raw RFC 6455 WebSocket client for the Chrome/Firefox DevTools (CDP) socket,
 * built on node:net + node:crypto only. Client frames are masked, fragmented
 * messages are reassembled, and ping/close are answered.
 */

const crypto = require("node:crypto");
const net = require("node:net");

const WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const OPCODES = { continuation: 0x0, text: 0x1, binary: 0x2, close: 0x8, ping: 0x9, pong: 0xa };

function failure(code, message, cause) {
  const error = new Error(message);
  error.code = code;
  if (cause) error.cause = cause;
  return error;
}

function acceptKey(key) {
  return crypto.createHash("sha1").update(key + WS_GUID).digest("base64");
}

function encodeFrame(opcode, payload) {
  const length = payload.length;
  let header;
  if (length < 126) {
    header = Buffer.alloc(2);
    header[1] = 0x80 | length;
  } else if (length < 65536) {
    header = Buffer.alloc(4);
    header[1] = 0x80 | 126;
    header.writeUInt16BE(length, 2);
  } else {
    header = Buffer.alloc(10);
    header[1] = 0x80 | 127;
    header.writeBigUInt64BE(BigInt(length), 2);
  }
  header[0] = 0x80 | opcode;
  const mask = crypto.randomBytes(4);
  const body = Buffer.alloc(length);
  for (let i = 0; i < length; i += 1) body[i] = payload[i] ^ mask[i & 3];
  return Buffer.concat([header, mask, body]);
}

class CdpSocket {
  constructor(socket, rest) {
    this.socket = socket;
    this.buffer = rest && rest.length ? rest : Buffer.alloc(0);
    this.fragments = [];
    this.fragmentOpcode = 0;
    this.closed = false;
    this.messageHandlers = [];
    this.closeHandlers = [];
    socket.on("data", (chunk) => {
      this.buffer = Buffer.concat([this.buffer, chunk]);
      this.drain();
    });
    socket.on("error", () => this.markClosed());
    socket.on("close", () => this.markClosed());
    if (this.buffer.length) this.drain();
  }

  static connect(url, timeoutMs) {
    const target = new URL(url);
    const timeout = timeoutMs || 5000;
    return new Promise((resolve, reject) => {
      if (target.protocol !== "ws:") {
        reject(failure("WS_PROTOCOL", `unsupported CDP URL protocol: ${target.protocol}`));
        return;
      }
      const key = crypto.randomBytes(16).toString("base64");
      const socket = net.connect({ host: target.hostname, port: target.port || 80 });
      let handshake = Buffer.alloc(0);
      let settled = false;
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        socket.destroy();
        reject(failure("WS_TIMEOUT", `WebSocket handshake with ${target.href} timed out`));
      }, timeout);
      function finish(error, value) {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        socket.removeListener("data", onHandshake);
        if (error) {
          socket.destroy();
          reject(error);
        } else {
          resolve(value);
        }
      }
      function onHandshake(chunk) {
        handshake = Buffer.concat([handshake, chunk]);
        const end = handshake.indexOf("\r\n\r\n");
        if (end === -1) {
          if (handshake.length > 65536) finish(failure("WS_HANDSHAKE", "WebSocket handshake response too large"));
          return;
        }
        const head = handshake.subarray(0, end).toString("latin1");
        const status = head.split("\r\n")[0] || "";
        if (!/ 101 /.test(status)) {
          finish(failure("WS_HANDSHAKE", `WebSocket upgrade refused: ${status}`));
          return;
        }
        const expected = acceptKey(key);
        if (!head.toLowerCase().includes(`sec-websocket-accept: ${expected.toLowerCase()}`)) {
          finish(failure("WS_HANDSHAKE", "WebSocket handshake returned a wrong accept key"));
          return;
        }
        finish(null, new CdpSocket(socket, handshake.subarray(end + 4)));
      }
      socket.on("connect", () => {
        socket.write(
          `GET ${target.pathname}${target.search} HTTP/1.1\r\n` +
          `Host: ${target.host}\r\n` +
          "Upgrade: websocket\r\n" +
          "Connection: Upgrade\r\n" +
          `Sec-WebSocket-Key: ${key}\r\n` +
          "Sec-WebSocket-Version: 13\r\n\r\n",
        );
      });
      socket.on("data", onHandshake);
      socket.on("error", (error) => finish(failure("WS_CONNECT", `cannot reach ${target.href}`, error)));
    });
  }

  onMessage(handler) {
    this.messageHandlers.push(handler);
  }

  onClose(handler) {
    this.closeHandlers.push(handler);
  }

  markClosed() {
    if (this.closed) return;
    this.closed = true;
    this.closeHandlers.forEach((handler) => handler());
  }

  drain() {
    for (;;) {
      const frame = this.nextFrame();
      if (!frame) return;
      if (frame.opcode === OPCODES.ping) {
        this.raw(OPCODES.pong, frame.payload);
        continue;
      }
      if (frame.opcode === OPCODES.pong) continue;
      if (frame.opcode === OPCODES.close) {
        this.raw(OPCODES.close, Buffer.alloc(0));
        this.socket.end();
        this.markClosed();
        return;
      }
      if (frame.opcode === OPCODES.text || frame.opcode === OPCODES.continuation || frame.opcode === OPCODES.binary) {
        if (frame.opcode !== OPCODES.continuation) this.fragmentOpcode = frame.opcode;
        this.fragments.push(frame.payload);
        if (!frame.fin) continue;
        const payload = Buffer.concat(this.fragments);
        this.fragments = [];
        if (this.fragmentOpcode === OPCODES.text) {
          const text = payload.toString("utf8");
          this.messageHandlers.forEach((handler) => handler(text));
        }
      }
    }
  }

  nextFrame() {
    if (this.buffer.length < 2) return null;
    const first = this.buffer[0];
    const second = this.buffer[1];
    const fin = (first & 0x80) !== 0;
    const opcode = first & 0x0f;
    const masked = (second & 0x80) !== 0;
    let length = second & 0x7f;
    let offset = 2;
    if (length === 126) {
      if (this.buffer.length < 4) return null;
      length = this.buffer.readUInt16BE(2);
      offset = 4;
    } else if (length === 127) {
      if (this.buffer.length < 10) return null;
      const big = this.buffer.readBigUInt64BE(2);
      if (big > BigInt(Number.MAX_SAFE_INTEGER)) throw failure("WS_FRAME", "frame length exceeds the safe integer range");
      length = Number(big);
      offset = 10;
    }
    const maskOffset = masked ? 4 : 0;
    if (this.buffer.length < offset + maskOffset + length) return null;
    const mask = masked ? this.buffer.subarray(offset, offset + 4) : null;
    const payload = Buffer.from(this.buffer.subarray(offset + maskOffset, offset + maskOffset + length));
    if (mask) for (let i = 0; i < payload.length; i += 1) payload[i] ^= mask[i & 3];
    this.buffer = this.buffer.subarray(offset + maskOffset + length);
    return { fin, opcode, payload };
  }

  raw(opcode, payload) {
    if (this.closed) return;
    this.socket.write(encodeFrame(opcode, payload));
  }

  sendText(text) {
    this.raw(OPCODES.text, Buffer.from(text, "utf8"));
  }

  close() {
    if (this.closed) return;
    this.raw(OPCODES.close, Buffer.alloc(0));
    this.socket.end();
    this.markClosed();
  }
}

module.exports = { CdpSocket, failure };

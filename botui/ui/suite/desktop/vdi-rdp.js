(function () {
    "use strict";

    function RDPAdapter(container, wsUrl, host, port) {
        this.container = container;
        this.wsUrl = wsUrl;
        this.host = host;
        this.port = port;
        this.ws = null;
        this.decoder = null;
        this._listeners = {};
    }

    RDPAdapter.prototype.connect = function () {
        var self = this;
        try {
            self.ws = new WebSocket(self.wsUrl);
            self.ws.binaryType = "arraybuffer";
        } catch (e) {
            self._emit("error", { detail: "WebSocket creation failed: " + e.message });
            return;
        }

        self.ws.onopen = function () {
            self.ws.send(JSON.stringify({ host: self.host, port: self.port }));
        };

        self.ws.onmessage = function (event) {
            if (typeof event.data === "string") {
                try {
                    var msg = JSON.parse(event.data);
                    if (msg.status === "connected" || msg.type === "connected") {
                        self._onTunnelConnected();
                    } else if (msg.error) {
                        self._emit("error", { detail: msg.error });
                    }
                } catch (e) {   }
                return;
            }
            if (self.decoder && typeof self.decoder.onData === "function") {
                self.decoder.onData(event.data);
            }
        };

        self.ws.onclose = function () {
            self._emit("disconnect", {});
        };

        self.ws.onerror = function () {
            self._emit("error", { detail: "WebSocket error" });
        };
    };

    RDPAdapter.prototype._onTunnelConnected = function () {
        var self = this;
        var decoder = window.RDPDecoder;
        if (decoder) {
            try {
                self.decoder = decoder;
                if (typeof decoder.attach === "function") {
                    decoder.attach(self.ws);
                }
            } catch (e) {
                self._emit("error", { detail: "RDP decoder attach failed: " + e.message });
                return;
            }
        }
        self._emit("connect", { decoder: !!decoder });
    };

    RDPAdapter.prototype.disconnect = function () {
        if (this.decoder && typeof this.decoder.detach === "function") {
            try { this.decoder.detach(); } catch (e) {   }
            this.decoder = null;
        }
        if (this.ws) {
            try { this.ws.close(); } catch (e) {   }
            this.ws = null;
        }
    };

    RDPAdapter.prototype.sendCtrlAltDel = function () {
        if (this.decoder && typeof this.decoder.sendCtrlAltDel === "function") {
            this.decoder.sendCtrlAltDel();
        }
    };

    RDPAdapter.prototype.clipboardPaste = function (text) {
        if (this.decoder && typeof this.decoder.clipboardPaste === "function") {
            this.decoder.clipboardPaste(text);
        }
    };

    RDPAdapter.prototype.releaseKeyboard = function () {
        if (document.activeElement && typeof document.activeElement.blur === "function") {
            document.activeElement.blur();
        }
    };

    RDPAdapter.prototype._emit = function (name, detail) {
        var callbacks = this._listeners[name] || [];
        for (var i = 0; i < callbacks.length; i++) {
            try { callbacks[i](detail); } catch (e) {   }
        }
    };

    RDPAdapter.prototype.addEventListener = function (name, fn) {
        if (!this._listeners[name]) this._listeners[name] = [];
        this._listeners[name].push(fn);
    };

    window.RDPAdapter = RDPAdapter;
})();

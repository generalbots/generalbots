"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("mail");
var selectedEmails = new Set();
var currentFolder = "inbox";
var composeSendAttempt = null;
function setComposeSending(sending) {
  var button = document.querySelector && document.querySelector('#compose-form [type="submit"]');
  if (!button) return;
  button.disabled = !!sending;
  if (sending) button.setAttribute("aria-busy", "true"); else button.removeAttribute("aria-busy");
}
function bumpComposeSession() { window.__mailComposeSession = (window.__mailComposeSession || 0) + 1; return window.__mailComposeSession; }
function openCompose() {
  var reopened = !!(window.GBMailDrafts && typeof window.GBMailDrafts.reopen === "function" &&
    window.GBMailDrafts.reopen());
  composeSendAttempt = null; bumpComposeSession();
  window.__mailComposeOpener = document.activeElement; setComposeSending(false);
  var modal = document.getElementById("compose-modal"); if (modal && modal.showModal) modal.showModal();
  var status = document.getElementById("compose-status"); if (status) status.textContent = "";
  if (!reopened) {
    resetComposeModel();
    if (window.GBMailDrafts && typeof window.GBMailDrafts.begin === "function") { window.GBMailDrafts.begin(); }
  }
  loadMailAccounts();
}
function resetComposeModel() {
  bumpComposeSession();
  if (window.GBMailDrafts && typeof window.GBMailDrafts.hideDock === "function") {
    window.GBMailDrafts.hideDock();
  }
  if (typeof window.resetSignatureInsertionState === "function") window.resetSignatureInsertionState();
  ["compose-to", "compose-cc", "compose-bcc", "compose-subject", "compose-in-reply-to", "compose-body-hidden"].forEach(function (id) {
    var field = document.getElementById(id);
    if (field) field.value = "";
  });
  var body = document.getElementById("compose-body");
  if (body) body.innerHTML = "";
  var form = document.getElementById("compose-form");
  if (form) {
    form.removeAttribute("data-draft-id");
    form.removeAttribute("data-client-draft-key");
  }
  if (window.GBRecipientChips && typeof window.GBRecipientChips.reset === "function") window.GBRecipientChips.reset();
  ["compose-track-opens", "compose-tracking-disclosure", "compose-notify-opens"].forEach(function (id) {
    var input = document.getElementById(id);
    if (input) input.checked = false;
  });
  if (window.GBMailDraftAttachments && typeof window.GBMailDraftAttachments.reset === "function") window.GBMailDraftAttachments.reset();
  else {
    window.__mailPendingAttachments = [];
    var chips = document.getElementById("compose-attachments");
    while (chips && chips.firstChild) chips.removeChild(chips.firstChild);
  }
  mailFormatHistory.undo = []; mailFormatHistory.redo = []; mailFormatRange = null;
  updateFormatButtons();
}
function closeCompose() {
  bumpComposeSession();
  var modal = document.getElementById("compose-modal"); if (modal && modal.close) modal.close();
}
function minimizeCompose() {
  if (window.GBMailDrafts && typeof window.GBMailDrafts.minimize === "function") { window.GBMailDrafts.minimize(); return; }
  closeCompose();
}
function discardCompose() {
  if (window.GBMailDrafts && typeof window.GBMailDrafts.discard === "function") { window.GBMailDrafts.discard(); return; }
  closeCompose();
}
function toggleCcBcc() { document.querySelectorAll(".cc-bcc").forEach(function (el) { el.style.display = el.style.display === "none" ? "flex" : "none"; }); }
function prepareSubmit() {
  var body = document.getElementById("compose-body"), hidden = document.getElementById("compose-body-hidden");
  if (body && hidden) hidden.value = body.innerHTML;
}
/* #4283 — toggle Bold/Italic/Underline in the active composer instead of nesting wrappers. */
var MAIL_FORMAT_TAGS={bold:["strong","b"],italic:["em","i"],underline:["u"]};
var mailFormatHistory={undo:[],redo:[]},mailFormatRange=null;
function formatSpec(c){var t=MAIL_FORMAT_TAGS[c];return t?{command:c,tag:t[0],tags:t}:null;}
function nodeTag(n){return n&&n.nodeType===1?String(n.tagName||n.nodeName||"").toLowerCase():"";}
function childList(n){return n&&(n.childNodes||n.children)||[];}
function isMarkNode(n,s){return!!n&&n.nodeType===1&&s.tags.indexOf(nodeTag(n))!==-1;}
function hasMark(n,s,b){var c=n&&n.nodeType===1?n:(n&&n.parentNode);while(c&&c!==b){if(isMarkNode(c,s))return true;c=c.parentNode;}return false;}
function closestMark(n,s,b){var c=n&&n.nodeType===1?n:(n&&n.parentNode);while(c&&c!==b){if(isMarkNode(c,s))return c;c=c.parentNode;}return null;}
function markAtPoint(b,p,s){var n=p&&p.node;if(!n)return null;if(n!==b){var m=closestMark(n,s,b);if(m)return m;if(n.nodeType===3&&n.parentNode){var o=Number(p.offset)||0,next=n.nextSibling,prev=n.previousSibling;if(o>=textValue(n).length&&next&&isMarkNode(next,s)&&!subtreeLength(next))return next;if(o<=0&&prev&&isMarkNode(prev,s)&&!subtreeLength(prev))return prev;}return null;}var k=childList(b),i=Number(p.offset)||0,a=k[i],p0=i>0?k[i-1]:null;if(a&&isMarkNode(a,s)&&!subtreeLength(a))return a;if(p0&&isMarkNode(p0,s)&&!subtreeLength(p0))return p0;return null;}
function mailTextNode(v){if(typeof document.createTextNode==="function")return document.createTextNode(v);var n=document.createElement("#text");n.nodeType=3;n.nodeValue=v;return n;}
function cloneShallow(n){if(typeof n.cloneNode==="function")return n.cloneNode(false);var c=document.createElement(nodeTag(n)||"span"),a=n.attributes||{};var names=typeof a.length==="number"?Array.prototype.slice.call(a).map(function(x){return x.name;}):Object.keys(a);names.forEach(function(k){if(typeof n.getAttribute==="function")c.setAttribute(k,n.getAttribute(k));});return c;}
function splitPath(n,t,s){
  if(n===t)return[t];if(!n||n.nodeType!==1)return[n];
  var branch=t;while(branch&&branch.parentNode!==n)branch=branch.parentNode;if(!branch)return[n];
  var kids=Array.prototype.slice.call(childList(n)),idx=kids.indexOf(branch),out=[];if(idx<0)return[n];
  var before=kids.slice(0,idx),after=kids.slice(idx+1),mid=splitPath(branch,t,s);
  if(before.length){var pre=cloneShallow(n);before.forEach(function(c){pre.appendChild(c);});out.push(pre);}
  if(isMarkNode(n,s))mid.forEach(function(c){out.push(c);});
  else{var wrap=cloneShallow(n);mid.forEach(function(c){wrap.appendChild(c);});out.push(wrap);}
  if(after.length){var post=cloneShallow(n);after.forEach(function(c){post.appendChild(c);});out.push(post);}
  return out;
}
function stripMark(n,s,b){
  while(true){var a=closestMark(n,s,b);if(!a||!a.parentNode)break;
    var p=a.parentNode,ref=a.nextSibling,repl=splitPath(a,n,s);p.removeChild(a);repl.forEach(function(c){p.insertBefore(c,ref);});}
}
function textValue(n){if(!n)return "";if(n.nodeType===3)return String(n.nodeValue!=null?n.nodeValue:(n.textContent||""));return String(n.textContent||"");}
function setTextValue(n,v){if(n.nodeType===3){try{n.nodeValue=v;}catch(e){}if(n.textContent!==v){try{n.textContent=v;}catch(e2){}}}else n.textContent=v;}
function subtreeLength(n){if(!n)return 0;if(n.nodeType===3)return textValue(n).length;var t=0;childList(n).forEach(function(c){t+=subtreeLength(c);});return t;}
function collectText(root){var nodes=[],total=0;function walk(n){childList(n).forEach(function(c){if(c.nodeType===3){var l=textValue(c).length;if(l){nodes.push({node:c,start:total,end:total+l});total+=l;}}else if(c.nodeType===1)walk(c);});}walk(root);return{nodes:nodes,total:total};}
function startOffsetOf(root,target){var total=0,found=false;function walk(n){if(found)return;if(n===target){found=true;return;}if(n.nodeType===3){total+=textValue(n).length;return;}childList(n).forEach(walk);}walk(root);return found?total:-1;}
function boundaryOffset(root,container,offset){
  if(!container)return null;
  if(container===root){var total=0,kids=childList(root),stop=Math.max(0,Math.min(Number(offset)||0,kids.length));for(var i=0;i<stop;i+=1)total+=subtreeLength(kids[i]);return total;}
  var start=startOffsetOf(root,container);if(start<0)return null;
  if(container.nodeType===3)return start+Math.max(0,Math.min(Number(offset)||0,textValue(container).length));
  var add=0,children=childList(container),stopAt=Math.max(0,Math.min(Number(offset)||0,children.length));for(var j=0;j<stopAt;j+=1)add+=subtreeLength(children[j]);return start+add;
}
function insideBody(n,b){if(!n||!b)return false;if(n===b)return true;if(typeof b.contains==="function"){try{return b.contains(n);}catch(e){}}var c=n;while(c){if(c===b)return true;c=c.parentNode;}return false;}
function mailSelection(){if(typeof window.getSelection==="function")return window.getSelection();if(document&&typeof document.getSelection==="function")return document.getSelection();return null;}
function locateOffset(body,offset,preferRight){var info=collectText(body);if(!info.nodes.length){var kids=childList(body),total=0,pos=kids.length;for(var i=0;i<kids.length;i+=1){var len=subtreeLength(kids[i]);if(offset<=total+len){pos=i;break;}total+=len;}return{node:body,offset:pos};}for(var j=0;j<info.nodes.length;j+=1){var e=info.nodes[j];if(offset<e.start||offset>e.end)continue;if(offset===e.start&&!preferRight)return j>0?{node:info.nodes[j-1].node,offset:textValue(info.nodes[j-1].node).length}:{node:e.node,offset:0};if(offset===e.end&&preferRight){if(j+1<info.nodes.length&&info.nodes[j+1].start===e.end)return{node:info.nodes[j+1].node,offset:0};return{node:e.node,offset:e.end-e.start};}return{node:e.node,offset:offset-e.start};}if(offset<=0)return{node:info.nodes[0].node,offset:0};var last=info.nodes[info.nodes.length-1];return{node:last.node,offset:textValue(last.node).length};}
function splitTextAt(body,offset){var info=collectText(body);for(var i=0;i<info.nodes.length;i+=1){var e=info.nodes[i];if(offset<=e.start||offset>=e.end)continue;var value=textValue(e.node),local=offset-e.start;setTextValue(e.node,value.slice(0,local));var right=mailTextNode(value.slice(local));e.node.parentNode.insertBefore(right,e.node.nextSibling);return right;}return null;}
function selectedTexts(body,start,end){return collectText(body).nodes.filter(function(e){return e.start>=start&&e.end<=end&&e.end>e.start;});}
function insertNodeAtOffset(body,offset,node){
  var info=collectText(body);
  for(var i=0;i<info.nodes.length;i+=1){var e=info.nodes[i];
    if(offset>e.start&&offset<e.end){var value=textValue(e.node),local=offset-e.start;setTextValue(e.node,value.slice(0,local));var right=mailTextNode(value.slice(local)),parent=e.node.parentNode;parent.insertBefore(right,e.node.nextSibling);parent.insertBefore(node,right);return node;}
    if(offset===e.start){e.node.parentNode.insertBefore(node,e.node);return node;}
    if(offset===e.end){var next=info.nodes[i+1];if(next&&next.start===e.end)next.node.parentNode.insertBefore(node,next.node);else e.node.parentNode.insertBefore(node,e.node.nextSibling);return node;}}
  body.appendChild(node);return node;
}
function restoreSelection(selection,range,body,start,end){
  if(!selection)return;var p1=locateOffset(body,start,true),p2=start===end?p1:locateOffset(body,end,false);var doc=body.ownerDocument||document,target=range;
  if(!target||typeof target.setStart!=="function"||typeof target.setEnd!=="function")target=doc&&typeof doc.createRange==="function"?doc.createRange():null;
  if(!target)return;
  try{target.setStart(p1.node,p1.offset);target.setEnd(p2.node,p2.offset);}catch(e){return;}
  if(typeof selection.addRange==="function"){try{if(typeof selection.removeAllRanges==="function")selection.removeAllRanges();selection.addRange(target);}catch(e2){}}
}
function collapseInto(selection,range,body,node){
  var doc=body.ownerDocument||document,target=range;
  if(!target||typeof target.setStart!=="function"||typeof target.setEnd!=="function")target=doc&&typeof doc.createRange==="function"?doc.createRange():null;
  if(!target)return;
  try{target.setStart(node,0);target.setEnd(node,0);if(typeof selection.addRange==="function"){if(typeof selection.removeAllRanges==="function")selection.removeAllRanges();selection.addRange(target);}}catch(e){}
}
function mergeMarks(body,spec){
  function attrCount(n){if(!n||!n.attributes)return 0;return typeof n.attributes.length==="number"?n.attributes.length:Object.keys(n.attributes).length;}
  function nextMark(n){var next=n.nextSibling;while(next&&next.nodeType===3&&!textValue(next))next=next.nextSibling;return next&&next.nodeType===1&&isMarkNode(next,spec)&&nodeTag(next)===nodeTag(n)&&attrCount(next)===0&&attrCount(n)===0?next:null;}
  function walk(n){Array.prototype.slice.call(childList(n)).forEach(function(c){if(c.nodeType!==1)return;if(isMarkNode(c,spec)&&attrCount(c)===0){var next=nextMark(c);while(next){while(childList(next).length)c.appendChild(childList(next)[0]);if(next.parentNode)next.parentNode.removeChild(next);next=nextMark(c);}}walk(c);});}
  walk(body);
}
function updateFormatButtons(){
  var body=document.getElementById("compose-body"),active={};
  if(body){var selection=mailSelection();if(selection&&selection.rangeCount){var range=selection.getRangeAt(0);
    if(range&&insideBody(range.startContainer,body)&&insideBody(range.endContainer,body)){
      var start=boundaryOffset(body,range.startContainer,range.startOffset),end=boundaryOffset(body,range.endContainer,range.endOffset);
      if(start!=null&&end!=null&&start!==end){if(start>end){var swap=start;start=end;end=swap;}
        ["bold","italic","underline"].forEach(function(cmd){var spec=formatSpec(cmd),nodes=selectedTexts(body,start,end);active[cmd]=nodes.length>0&&nodes.every(function(e){return hasMark(e.node,spec,body);});});
      }else if(start!=null&&end!=null){var point={node:range.startContainer,offset:range.startOffset};
        ["bold","italic","underline"].forEach(function(cmd){var spec=formatSpec(cmd);active[cmd]=!!markAtPoint(body,point,spec)||hasMark(point.node,spec,body);});}
    }}}
  var root=document.getElementById("compose-modal")||document,buttons=[];
  if(root&&typeof root.querySelectorAll==="function"){var found=root.querySelectorAll("[data-gb-command]");for(var i=0;i<found.length;i+=1)buttons.push(found[i]);}
  buttons.forEach(function(button){var command=button&&typeof button.getAttribute==="function"?button.getAttribute("data-gb-command"):"";if(String(command||"").indexOf("mail.")!==0)return;var name=command.slice(5);if(!formatSpec(name))return;button.setAttribute("aria-pressed",active[name]?"true":"false");});
}
function rememberMailFormatRange(body){var s=mailSelection();if(!body||!s||!s.rangeCount)return mailFormatRange;var r=s.getRangeAt(0);if(!r||!insideBody(r.startContainer,body)||!insideBody(r.endContainer,body))return mailFormatRange;try{mailFormatRange=r.cloneRange?r.cloneRange():r;}catch(e){mailFormatRange=r;}return mailFormatRange;}
function restoreMailFormatRange(body){var s=mailSelection();if(!body||!s||!mailFormatRange)return false;try{if(typeof s.removeAllRanges==="function")s.removeAllRanges();if(typeof s.addRange==="function")s.addRange(mailFormatRange);}catch(e){return false;}return true;}
function formatText(command){
  var spec=formatSpec(command),body=document.getElementById("compose-body");if(!body)return false;
  if(!spec){if(typeof body.focus==="function")body.focus();return false;}
  rememberMailFormatRange(body);
  var selection=mailSelection();if(!selection||!selection.rangeCount||!insideBody(selection.getRangeAt(0).startContainer,body)||!insideBody(selection.getRangeAt(0).endContainer,body)){restoreMailFormatRange(body);selection=mailSelection();}
  if(!selection||!selection.rangeCount)return false;
  var range=selection.getRangeAt(0);if(!range||!insideBody(range.startContainer,body)||!insideBody(range.endContainer,body)){restoreMailFormatRange(body);range=selection.getRangeAt(0);}
  if(!range||!insideBody(range.startContainer,body)||!insideBody(range.endContainer,body))return false;
  var start=boundaryOffset(body,range.startContainer,range.startOffset),end=boundaryOffset(body,range.endContainer,range.endOffset);if(start==null||end==null)return false;
  if(typeof body.focus==="function")body.focus();
  restoreMailFormatRange(body);selection=mailSelection();range=selection&&selection.rangeCount?selection.getRangeAt(0):range;
  if(start>end){var swap=start;start=end;end=swap;}
  mailFormatHistory.undo.push({html:body.innerHTML,start:start,end:end}); mailFormatHistory.undo=mailFormatHistory.undo.slice(-50); mailFormatHistory.redo=[];
  if(start===end){
    var point={node:range.startContainer,offset:range.startOffset},ancestor=markAtPoint(body,point,spec);
    if(ancestor){
      if(!subtreeLength(ancestor)){var ep=ancestor.parentNode,em=mailTextNode("");if(ep){if(childList(ancestor).length){while(ancestor.firstChild)ep.insertBefore(ancestor.firstChild,ancestor);ep.removeChild(ancestor);}else{ep.replaceChild(em,ancestor);collapseInto(selection,range,body,em);}}else restoreSelection(selection,range,body,start,end);}
      else{var marker=mailTextNode("");insertNodeAtOffset(body,start,marker);stripMark(marker,spec,body);collapseInto(selection,range,body,marker);}
    }else{var emptyMark=document.createElement(spec.tag);insertNodeAtOffset(body,start,emptyMark);collapseInto(selection,range,body,emptyMark);}
    updateFormatButtons();return true;
  }
  splitTextAt(body,start);splitTextAt(body,end);
  var selected=selectedTexts(body,start,end);
  if(!selected.length){updateFormatButtons();return false;}
  var allMarked=selected.every(function(e){return hasMark(e.node,spec,body);});
  selected.forEach(function(e){
    if(allMarked)stripMark(e.node,spec,body);
    else if(!hasMark(e.node,spec,body)){var parent=e.node.parentNode;if(!parent)return;var wrapper=document.createElement(spec.tag);parent.insertBefore(wrapper,e.node);parent.removeChild(e.node);wrapper.appendChild(e.node);}
  });
  mergeMarks(body,spec);restoreSelection(selection,range,body,start,end);
  updateFormatButtons();return true;
}
// #3675 — the compose toolbar advertises Ctrl+B / Ctrl+I / Ctrl+U.
if (!window.__gbMailFormatKeysBound) {
  window.__gbMailFormatKeysBound = true;
  document.addEventListener("keydown", function (event) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    var body = document.getElementById("compose-body");
    if (!body || !(event.target === body || body.contains(event.target))) return;
    if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(event, { dialog: true, editor: true })) return;
    var key = String(event.key || "").toLowerCase();
    if ((key === "z" || key === "y") && !event.altKey) {
      var redo = key === "y" || event.shiftKey;
      var stack = redo ? mailFormatHistory.redo : mailFormatHistory.undo;
      if (!stack.length) return;
      var current = mailSelection(), currentRange = current && current.rangeCount ? current.getRangeAt(0) : null;
      var currentStart = currentRange && insideBody(currentRange.startContainer, body) ? boundaryOffset(body, currentRange.startContainer, currentRange.startOffset) : null;
      var currentEnd = currentRange && insideBody(currentRange.endContainer, body) ? boundaryOffset(body, currentRange.endContainer, currentRange.endOffset) : null;
      var entry = stack.pop();
      (redo ? mailFormatHistory.undo : mailFormatHistory.redo).push({html:body.innerHTML,start:currentStart==null?entry.start:currentStart,end:currentEnd==null?entry.end:currentEnd});
      event.preventDefault(); event.stopPropagation();
      body.innerHTML = entry.html;
      if (current && currentRange) restoreSelection(current, currentRange, body, entry.start, entry.end);
      if (typeof body.focus === "function") body.focus();
      updateFormatButtons();
      return;
    }
    var command = key === "b" ? "bold" : key === "i" ? "italic" : key === "u" ? "underline" : "";
    if (!command) return;
    event.preventDefault(); event.stopPropagation();
    formatText(command);
  });
}
if (!window.__gbMailFormatStateBound) {
  window.__gbMailFormatStateBound = true;
  ["selectionchange", "keyup", "mouseup", "input"].forEach(function (name) {
    document.addEventListener(name, function () {
      if (name === "input") { mailFormatHistory.undo = []; mailFormatHistory.redo = []; }
      else rememberMailFormatRange(document.getElementById("compose-body"));
      updateFormatButtons();
    });
  });
}
if (!window.__gbMailFormatPointerBound) {
  window.__gbMailFormatPointerBound = true;
  document.addEventListener("mousedown", function (event) {
    var btn = event.target && event.target.closest ? event.target.closest("#compose-modal [data-gb-command]") : null;
    if (!btn) return;
    var cmd = btn.getAttribute("data-gb-command") || "";
    if (["mail.bold", "mail.italic", "mail.underline", "mail.bulleted-list", "mail.numbered-list", "mail.insert-link", "mail.insert-image", "mail.insert-signature", "mail.insert-template"].indexOf(cmd) < 0) return;
    var body = document.getElementById("compose-body");
    rememberMailFormatRange(body);
    if (body && typeof body.focus === "function") body.focus();
    restoreMailFormatRange(body);
    if (event.preventDefault) event.preventDefault();
  }, true);
}
window.formatText = formatText;
function mailT(key, fallback, params) { return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback; }
function isOAuth2Account(account) {
  if (!account) return false;
  var mode = String(account.auth_mode || "").toLowerCase();
  var provider = String(account.oauth_provider || account.provider || "").toLowerCase();
  return mode === "oauth2" || provider === "zitadel";
}
var mailAccountsPromise = null;
function renderComposeAccounts() {
  var select = document.getElementById("compose-account");
  if (!select) return;
  var accounts = window.MailAccounts || [], previous = select.value;
  while (select.firstChild) select.removeChild(select.firstChild);
  accounts.forEach(function (account) {
    var option = document.createElement("option");
    option.value = String(account.id || "");
    option.textContent = account.display_name
      ? account.display_name + " <" + (account.email || "") + ">"
      : account.email || String(account.id || "");
    select.appendChild(option);
  });
  var chosen = accounts.filter(function (a) { return a.is_primary; })[0] || accounts[0];
  var stillThere = accounts.some(function (a) { return String(a.id || "") === previous; });
  var target = stillThere ? previous : chosen ? String(chosen.id || "") : "";
  if (target) select.value = target;
}
function loadMailAccounts(force) {
  if (!force && mailAccountsPromise) return mailAccountsPromise;
  mailAccountsPromise = mailSessionReady().then(function () {
    if (!mailHasSession()) {
      window.MailAccounts = []; window.MailOAuthAccountIds = [];
      renderComposeAccounts();
      return [];
    }
    return mailFetch("/api/email/accounts", { headers: mailAuthHeaders(mailSuiteToken()) }).then(function (response) {
      if (!response.ok) throw new Error("accounts request failed");
      return response.json();
    }).then(function (result) {
      var list = result && Array.isArray(result.data) ? result.data : Array.isArray(result) ? result : [];
      window.MailAccounts = list;
      window.MailOAuthAccountIds = list.filter(isOAuth2Account).map(function (a) { return String(a.id || ""); });
      renderComposeAccounts();
      return list;
    }).catch(function () {
      mailAccountsPromise = null; window.MailAccounts = []; window.MailOAuthAccountIds = [];
      renderComposeAccounts();
      return [];
    });
  });
  return mailAccountsPromise;
}
function currentAccountId() {
  var select = document.getElementById("compose-account");
  if (select && select.value) return select.value;
  var active = document.querySelector(".account-item.active[data-account-id], .account-item.selected[data-account-id]");
  if (active && active.getAttribute("data-account-id")) return active.getAttribute("data-account-id");
  var accounts = window.MailAccounts || [];
  var chosen = accounts.filter(function (a) { return a.is_primary; })[0] || accounts[0];
  return chosen ? String(chosen.id || "") : "";
}
function connectAccountOAuth(accountId, token) {
  if (!accountId) return Promise.resolve(true);
  var account = (window.MailAccounts || []).filter(function (a) { return String(a.id || "") === String(accountId); })[0];
  if (!isOAuth2Account(account)) return Promise.resolve(true);
  if (!token && !mailHasSession()) return Promise.resolve(false);
  return mailFetch("/api/email/accounts/" + encodeURIComponent(accountId) + "/oauth", {
    method: "POST", headers: mailAuthHeaders(token), body: JSON.stringify(token ? { access_token: token } : {}),
  }).then(function (response) { return response.ok; }).catch(function () { return false; });
}
function mailStatus(message, kind) {
  var region = document.getElementById("compose-status");
  if (region) region.textContent = message || "";
  if (typeof window.showNotification === "function") window.showNotification(message, kind === "error" ? "error" : "success");
}
function notifySendFailure(detail) {
  var reason = String(detail || "").trim();
  if (!reason) reason = mailT("gb-state-error-desc", "The request failed. Check your connection and try again.");
  mailStatus(mailT("error-email-send-failed", "Failed to send email: { $message }", { message: reason.slice(0, 400) }), "error");
}
function fileToBase64(file) {
  return new Promise(function (resolve, reject) {
    var reader = new FileReader();
    reader.onload = function () {
      var result = String(reader.result || "");
      resolve(result.indexOf(",") >= 0 ? result.split(",")[1] : "");
    };
    reader.onerror = function () { reject(reader.error || new Error("attachment read failed")); };
    reader.readAsDataURL(file);
  });
}
function pendingAttachmentPayload() {
  var files = window.GBMailDraftAttachments && typeof window.GBMailDraftAttachments.claim === "function"
    ? window.GBMailDraftAttachments.claim()
    : Array.isArray(window.__mailPendingAttachments) ? window.__mailPendingAttachments.slice() : [];
  return Promise.all(files.map(function (file) {
    return fileToBase64(file).then(function (content) {
      var payload = { filename: file.name, mime: file.type || "application/octet-stream", content_base64: content };
      if (file.__inlineCid) { payload.content_id = file.__inlineCid; payload.disposition = "inline"; }
      return payload;
    }, function (cause) {
      var failure = new Error("attachment read failed");
      failure.attachmentName = file && file.name ? String(file.name) : "";
      failure.cause = cause; throw failure;
    });
  }));
}
function notifyAttachmentFailure(error) {
  var name = error && error.attachmentName ? String(error.attachmentName) : "";
  var message = name
    ? mailT("mail-attachment-unreadable", "{name} could not be read. The message was not sent: remove this attachment or select the file again.", { name: name })
    : mailT("mail-attachment-unreadable-generic", "An attachment could not be read. The message was not sent: remove it or select the file again.");
  mailStatus(message, "error");
}
function onComposeSubmit(event) {
  var form = event.target;
  if (!form || form.id !== "compose-form") return;
  event.preventDefault();
  if (event.stopPropagation) event.stopPropagation();
  if (composeSendAttempt) return;
  prepareSubmit();
  var accountId = currentAccountId();
  if (!accountId) {
    notifySendFailure(mailT("mail-ui-no-account", "No mail account is selected: set up an account (smtp_server, smtp_port, username, password) in Settings › Mail."));
    return;
  }
  var chips = window.GBRecipientChips;
  if (chips && typeof chips.hasInvalid === "function") {
    var invalid = chips.hasInvalid();
    if (invalid.length) {
      var region = document.getElementById("compose-recipient-status");
      if (region) region.textContent = mailT("mail-recipient-fix-invalid", "Fix the highlighted address before sending: {address}", { address: invalid[0].email });
      var field = document.getElementById(invalid[0].field === "to" ? "compose-to" : "compose-" + invalid[0].field);
      if (field) field.focus();
      return;
    }
  }
  var recipientsFor = function (name, inputId) {
    if (chips && typeof chips.valueFor === "function") { var value = chips.valueFor(name); if (value) return value; }
    var input = document.getElementById(inputId);
    return input ? String(input.value || "").trim() : "";
  };
  var toValue = recipientsFor("to", "compose-to");
  if (!toValue) { mailStatus(mailT("mail-recipient-required", "Add at least one recipient."), "error"); return; }
  var hiddenBody = document.getElementById("compose-body-hidden"), scheduled = form.querySelector('input[name="scheduled_at"]');
  var payload = {
    account_id: accountId, to: toValue, subject: (document.getElementById("compose-subject") || {}).value || "",
    body: hiddenBody ? hiddenBody.value || "" : "", is_html: true,
    track_opens: !!(document.getElementById("compose-track-opens") || {}).checked,
    tracking_disclosure: !!(document.getElementById("compose-tracking-disclosure") || {}).checked,
    notify_opens: !!(document.getElementById("compose-notify-opens") || {}).checked,
  };
  var cc = recipientsFor("cc", "compose-cc"), bcc = recipientsFor("bcc", "compose-bcc");
  if (cc.trim()) payload.cc = cc.trim();
  if (bcc.trim()) payload.bcc = bcc.trim();
  if (scheduled && scheduled.value) payload.scheduled_at = scheduled.value;
  var thread = document.getElementById("compose-in-reply-to");
  if (thread && thread.value.trim()) payload.in_reply_to = thread.value.trim();
  var oauthToken = mailAccessToken(), suiteToken = mailSuiteToken(); var attempt = composeSendAttempt = {};
  setComposeSending(true);
  pendingAttachmentPayload().then(function (attachments) {
    if (attachments.length) payload.attachments = attachments;
    return null;
  }, function (error) { return { attachmentError: error }; }).then(function (failure) {
    if (failure && failure.attachmentError) { notifyAttachmentFailure(failure.attachmentError); return { ok: false, reported: true }; }
    return connectAccountOAuth(accountId, oauthToken).then(function (connected) {
      if (!connected) {
        return { ok: false, detail: mailT("mail-ui-oauth-not-connected",
          "The mail account has no OAuth2 token: reconnect the account in Settings › Mail (auth_mode = oauth2).") };
      }
      return mailFetch("/api/email/send", { method: "POST", headers: mailAuthHeaders(suiteToken), body: JSON.stringify(payload) }).then(function (response) {
        if (response.ok) {
          var parse = typeof response.json === "function"
            ? response.json().catch(function () { return {}; })
            : Promise.resolve({});
          return parse.then(function (body) {
            var message = body && typeof body.message === "string" ? body.message.trim() : "";
            return { ok: true, detail: "", message: message };
          });
        }
        return response.text().then(function (text) {
          var detail = String(text || "").trim();
          if (detail.length > 400 || detail.indexOf("<") !== -1) detail = "";
          return { ok: false, detail: detail };
        }).catch(function () { return { ok: false, detail: "" }; });
      });
    });
  }).then(function (result) {
    if (composeSendAttempt !== attempt) return;
    if (!result.ok) { if (!result.reported) notifySendFailure(result.detail); return; }
    if (window.GBMailDrafts && typeof window.GBMailDrafts.forget === "function") window.GBMailDrafts.forget();
    else if (window.GBMailDrafts && typeof window.GBMailDrafts.clear === "function") window.GBMailDrafts.clear();
    resetComposeModel();
    mailStatus(result.message || mailT("mail-sent", "Email sent"), "success");
    if (window.GBMailQueue && typeof window.GBMailQueue.refresh === "function") window.GBMailQueue.refresh();
    closeCompose();
    if (typeof refreshMailList === "function") refreshMailList();
  }).catch(function () { if (composeSendAttempt === attempt) notifySendFailure(); }).finally(function () {
    if (composeSendAttempt === attempt) { composeSendAttempt = null; setComposeSending(false); }
  });
}
if (!window.__mailComposeSubmitBound) {
  window.__mailComposeSubmitBound = true;
  document.addEventListener("submit", onComposeSubmit, true);
}
window.loadMailAccounts = loadMailAccounts;
window.connectAccountOAuth = connectAccountOAuth;
window.getSelectedMailAccountId = currentAccountId;
window.isMailOAuth2Account = isOAuth2Account;
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", function () { loadMailAccounts(); });
else loadMailAccounts();
updateFormatButtons();

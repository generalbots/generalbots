"use strict";
// Exercises the shipped UI adapter: canonical clock units, safe rendering,
// boundary seeks, trim enforcement and late-response isolation.
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
let deck = "deck", slide = 0, last, lastRegister, nonce=0;
const document = {readyState:"loading", addEventListener(){}, createElement(){return {style:{},textContent:"",parentNode:null};}};
const STM = {deck:()=>deck,slide:()=>slide,mediaSlideId:"stable-slide",mediaRevision:"2026-01-01T00:00:00Z"};
let resolve;
const activeFixtures={1499:[0],1500:[1],3000:[],100:[0],2500:[]};
const window = {crypto:{randomUUID:()=>"nonce-"+(++nonce)},SlidesTableMedia:STM,GBSlidesCore:{preview(op,input,ctx){ last={op,input,ctx};
 if(input.at_ms!=null) return Promise.resolve({cues,active_ids:activeFixtures[input.at_ms] || []});
 lastRegister=last;return new Promise(r=>{resolve=r;}); }}};
vm.runInNewContext(fs.readFileSync(require("node:path").join(__dirname,"../slides/modules/45_stm_captions_init.js"),"utf8"),{window,document,Date,Promise,Error,URL,Blob});
const cues=[{id:0,start_ms:0,end_ms:1500,text:"One <b>日本"},{id:1,start_ms:1500,end_ms:3000,text:"Two"}];
function node() {
 const handlers={};
 const parent={appendChild(el){this.overlay=el;el.parentNode=this;}};
 return {isConnected:true,parentNode:parent,currentTime:1.499,setAttribute(){},closest(){return null;},pause(){this.paused=true;},addEventListener(k,f){handlers[k]=f;},fire(k){handlers[k]();}};
}
(async()=>{
 const n=node(), item={id:"m",captions:{webvtt:"WEBVTT",language:"ja"}};
 STM.bindCaptions(n,item); resolve({cues}); await Promise.resolve();await Promise.resolve();await Promise.resolve();
 assert.equal(last.op,"captions");assert.equal(last.ctx.revision,1767225600000);
 assert.equal(n.parentNode.overlay.textContent,"One <b>日本");
 assert(last.ctx.sessionId.length<=128);
 n.currentTime=1.5;n.fire("seeking");await Promise.resolve();await Promise.resolve();assert.equal(n.parentNode.overlay.textContent,"Two");
 n.currentTime=3;n.fire("timeupdate");await Promise.resolve();await Promise.resolve();assert.equal(n.parentNode.overlay.textContent,"");
 n.currentTime=.1;n.fire("seeked");await Promise.resolve();await Promise.resolve();assert.equal(n.parentNode.overlay.textContent,"One <b>日本");
 slide=1;n.fire("timeupdate");assert.equal(n.parentNode.overlay.textContent,"");slide=0;
 const late=node(); STM.bindCaptions(late,item);slide=2;resolve({cues});await Promise.resolve();
 assert.equal(late.parentNode.overlay,undefined);slide=0;
 const trimmed=node();trimmed.currentTime=2.5;
 STM.bindCaptions(trimmed,{...item,start_time:1.5,end_time:2.5});resolve({cues});await Promise.resolve();await Promise.resolve();await Promise.resolve();
 assert.equal(lastRegister.input.trim_start_ms,1500);assert.equal(lastRegister.input.trim_end_ms,2500);
 assert.equal(last.input.text,undefined);assert.equal(last.input.at_ms,2500);
 assert.equal(trimmed.parentNode.overlay.textContent,"");assert.equal(trimmed.paused,true);
 delete window.GBSlidesCore;
 await assert.rejects(STM.captionPreview(item,"draft","en"),/worker_unavailable/);
 console.log("PASS caption adapter: safe text, boundary/seek/trim, slide isolation, late response, unavailable preview");
})().catch(e=>{console.error(e);process.exitCode=1;});

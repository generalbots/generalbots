"use strict";
// Exercise the Settings directory with a read-only fake transport.
// No connection, login or privileged request is made.
const path = require("node:path");
const vm = require("node:vm");
const fs = require("node:fs");
const test = require('node:assert/strict');
class El {
  constructor() { this.children=[]; this.isConnected=true; this.attributes={}; }
  append(item) { this.children.push(item); }
  replaceChildren() { this.children=[]; }
  setAttribute(k,v) {this.attributes[k]=v;}
}
const document={cookie:'csrf_token=sample%20value',createElement:()=>new El()};
let responses=[];
let calls=[];
const window={__GBSettingsMain:{apiUrl:path=>'/api/directory'+path},GBSession:{fetch:async(url,opts)=>{
  calls.push([url,opts]);
  return responses.shift();
}}};
const script=path.join(__dirname, '../ui/suite/settings/main/06_users_groups.js');
vm.runInNewContext(fs.readFileSync(script, 'utf8'), {document,window,URLSearchParams});
const {directory,request} = window.__GBSettingsMain._ugCommon;
const list=new El();
list.nextElementSibling=new El();
let search='A & B';
const view=directory('users',list,()=>({q:search,status:'active'}),(el,rows)=>el.rows=rows,'empty');
const ok=(rows,total=34)=>({ok:true,json:async()=>({rows,total,per_page:25})});
(async()=>{
  responses.push(ok([{username:'First'}]));
  await view.load(1);
  test.match(calls[0][0], /workspace\/users\?page=1&q=A\+%26\+B&status=active/);
  test.equal(calls[0][1].credentials,'same-origin');
  test.equal(list.rows[0].username,'First');
  test.equal(list.nextElementSibling.children[1].disabled,true);
  test.equal(list.nextElementSibling.children[2].disabled,false);
  let finish;
  responses.push(new Promise(r=>finish=r),ok([{username:'Latest'}],1));
  const stale=view.load(2);
  search='Latest';
  await view.load(1);
  finish(ok([{username:'Stale'}]));
  await stale;
  test.equal(list.rows[0].username,'Latest');
  test.equal(list.nextElementSibling.children[2].disabled,true);
  responses.push({ok:false,status:403});
  await view.load();
  test.match(list.children[0].textContent,/Administrator/);
  responses.push({ok:true,status:204});
  await request('/users/create','POST',new URLSearchParams({username:'example'}));
  const last=calls.at(-1)[1];
  test.equal(last.headers['X-CSRF-Token'],'sample value');
  test.equal(last.headers.Prefer,'return=minimal');
  test.equal(last.body.toString(),'username=example');
  console.log('PASS administrator paging, filters, stale requests, forbidden state, session and form encoding');
})().catch(e=>{console.error(e);process.exitCode=1;});

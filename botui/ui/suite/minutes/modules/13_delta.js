"use strict";
(function(){
  function apply(payload){
    var root=document.querySelector("#minutes-content, .minutes-content, main");
    (payload.ops||[]).forEach(function(op){
      if(op.op==="append_section" && root){
        var sec=document.createElement("section");
        var heading=document.createElement("h3");
        heading.textContent=op.title||"";
        var paragraph=document.createElement("p");
        paragraph.textContent=op.text||"";
        sec.appendChild(heading);
        sec.appendChild(paragraph);
        root.appendChild(sec);
      }
      if(op.op==="set_action_item" && root){ var li=document.createElement("div"); li.className="action-item"; li.textContent=(op.owner?op.owner+": ":"")+(op.text||"")+(op.due?" ("+op.due+")":""); root.appendChild(li); }
    });
  }
  if(window.GBDocDelta) window.GBDocDelta.register("minutes", apply);
  else document.addEventListener("DOMContentLoaded", function(){ if(window.GBDocDelta) window.GBDocDelta.register("minutes", apply); });
})();

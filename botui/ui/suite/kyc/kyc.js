if (window.GBAppLifecycle) GBAppLifecycle.begin("kyc");
(function(){
var verifications=[];
var signatures=[];
var certificates=[];
var currentTab='verifications';
var selectedSignDoc=null;

var kit = window.GBAppKit;
function gbT(key,fallback){ return typeof window.gbT==='function'?window.gbT(key,fallback):fallback; }
function escapeHtml(str){ return kit.escapeHtml(str); }
function showFeedback(msg,type){
    var host=document.querySelector('.kyc-modal-overlay.visible [data-kyc-feedback]') ||
        document.querySelector('.kyc-container [data-kyc-feedback]');
    if(host){
        host.textContent=msg;
        if(type==='error') host.scrollIntoView({block:'nearest'});
    }
    else kit.showFeedback('kyc', msg, type);
}
async function apiCall(url,options){
    var result=await apiDetailed(url,options);
    return result.ok ? result.data : null;
}
async function apiDetailed(url,options){
    var result=await kit.apiCallDetailed('kyc', url, options);
    if(result.status===403){
        showFeedback(gbT('error-permission-denied',"You don't have permission to perform this action."),'error');
    }
    return result;
}

function resetStateHost(host){ if(host) host.innerHTML=''; }
function renderLoadingState(host,shape){
    if(!host) return null;
    resetStateHost(host);
    if(window.gbStates) return window.gbStates.skeleton(host, shape||'list');
    host.innerHTML='<div class="kyc-empty" role="status" aria-live="polite">'+escapeHtml(gbT('xrm-loading','Loading…'))+'</div>';
    return null;
}
function renderEmptyState(host,spec){
    if(!host) return null;
    var options=spec||{};
    resetStateHost(host);
    if(window.gbStates) return window.gbStates.empty(host, options);
    host.innerHTML='<div class="kyc-empty" role="status" aria-live="polite">'+escapeHtml(gbT(options.titleKey, options.titleFallback))+'</div>';
    return null;
}
function renderErrorState(host,retry,shape){
    if(!host) return null;
    resetStateHost(host);
    var options={shape:shape||'list',retry:retry};
    if(window.gbStates) return window.gbStates.error(host, options);
    host.innerHTML='<div class="kyc-empty" role="alert" aria-live="assertive">'+escapeHtml(gbT('gb-state-error-title','Could not load this content'))+'</div>';
    return null;
}
function renderDeniedState(host,retry,shape){
    if(!host) return null;
    resetStateHost(host);
    var options={errorTitleKey:'xrm-kyc-unavailable',errorTitleFallback:'KYC data unavailable',shape:shape||'list',retry:retry};
    if(window.gbStates) return window.gbStates.error(host, options);
    host.innerHTML='<div class="kyc-empty" role="alert" aria-live="assertive">'+escapeHtml(gbT('xrm-kyc-unavailable','KYC data unavailable'))+'</div>';
    return null;
}

function switchTab(tab,btn){
    currentTab=tab;
    kit.switchTab(tab, btn, {
        tabSelector: '.kyc-tabs [role="tab"]',
        panelSelector: '.kyc-panel',
        panelId: function(t){ return t === 'verifications' ? 'panel-verifications' : 'kyc-panel-' + t; }
    });
}

function statBucket(status){
    var value=String(status==null?'':status).toLowerCase();
    if(window.GBKycReview && typeof window.GBKycReview.statusKey==='function') return window.GBKycReview.statusKey(value);
    if(value==='approved') return 'verified';
    if(value==='rejected'||value==='expired') return 'failed';
    return 'pending';
}

function updateStats(){
    var rows=Array.isArray(verifications)?verifications:[];
    var counts={pending:0,verified:0,failed:0};
    rows.forEach(function(v){
        var bucket=statBucket(v && v.status);
        if(!Object.prototype.hasOwnProperty.call(counts,bucket)) bucket='pending';
        counts[bucket]+=1;
    });
    // Every card classifies into exactly one bucket, so the total can never read
    // below the sum of its parts.
    var total=Math.max(counts.pending+counts.verified+counts.failed,rows.length);
    var values={
        'kyc-stat-pending': counts.pending,
        'kyc-stat-verified': counts.verified,
        'kyc-stat-failed': counts.failed,
        'kyc-stat-total': total,
        'stat-pending': counts.pending,
        'stat-verified': counts.verified,
        'stat-failed': counts.failed,
        'stat-total': total
    };
    var kit=window.GBAppKit;
    if(kit && typeof kit.setStatValues==='function') kit.setStatValues(values);
    Object.keys(values).forEach(function(id){ var el=document.getElementById(id); if(el) el.textContent=String(values[id]); });
}

function renderVerifications(list, options){
    var rows=Array.isArray(list)?list:verifications;
    if (window.GBKycReview && typeof window.GBKycReview.render === 'function') {
        return window.GBKycReview.render(rows, options);
    }
    var grid=document.getElementById('verifications-grid');
    if(!grid)return;
    if(rows.length===0){
        renderEmptyState(grid,{
            icon:'search',
            titleKey:'xrm-kyc-no-verifications',
            titleFallback:'No Verifications',
            descKey:'xrm-kyc-no-pending',
            descFallback:'No pending verifications at this time'
        });
        return;
    }
    grid.innerHTML=rows.map(function(v){
        var level=v.risk_level||'low';
        var statusClass=v.status==='approved'?'verified':(v.status==='rejected'?'failed':'pending');
        var id = escapeHtml(String(v.id == null ? '' : v.id));
        var reasons=(v.reasons||[]).map(function(code){
            return '<span class="kyc-badge">'+escapeHtml(gbT('xrm-kyc-reason-'+String(code).replace(/_/g,'-'), code))+'</span>';
        }).join(' ');
        var documents=(v.documents||[]).length?(v.documents||[]).map(function(name){return escapeHtml(name)}).join(', '):gbT('xrm-kyc-no-documents','No identity document on file');
        var decision=v.reviewed_by_name?('<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('xrm-kyc-decided-by','Decided by'))+'</span><span>'+escapeHtml(v.reviewed_by_name)+(v.decision_reason?' — '+escapeHtml(v.decision_reason):'')+'</span></div>'):'';
        var terminal=['approved','rejected','expired'].indexOf(v.status)>=0;
        return '<div class="kyc-card">'
            +'<div class="kyc-card-header"><span class="kyc-card-title">'+escapeHtml(v.kind||'Identity check')+'</span><span class="kyc-badge '+statusClass+'">'+escapeHtml(String(v.status||''))+'</span></div>'
            +'<div class="kyc-card-body">'
            +'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('xrm-kyc-risk-score','Risk score'))+'</span><span>'+escapeHtml(v.risk_score!=null?String(v.risk_score):'N/A')+' · '+escapeHtml(gbT('xrm-kyc-risk-'+level, level))+'</span></div>'
            +(reasons?'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('xrm-kyc-reasons','Reasons'))+'</span><span>'+reasons+'</span></div>':'')
            +'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('xrm-kyc-documents','Documents'))+'</span><span>'+documents+'</span></div>'
            +decision
            +'</div>'
            +'<div class="kyc-card-actions">'
            +(!terminal?'<button type="button" class="kyc-btn kyc-btn-success" data-kyc-action="verify" data-kyc-id="'+id+'">'+escapeHtml(gbT('xrm-kyc-approve','Approve'))+'</button><button type="button" class="kyc-btn kyc-btn-danger" data-kyc-action="reject" data-kyc-id="'+id+'">'+escapeHtml(gbT('xrm-kyc-reject','Reject'))+'</button>':'')
            +'<button type="button" class="kyc-btn" data-kyc-action="history" data-kyc-id="'+id+'">'+escapeHtml(gbT('xrm-kyc-history','Decision history'))+'</button>'
            +'</div></div>';
    }).join('');
}

function docTypeLabel(type){
    var key='kyc-mvp-doc-'+String(type||'other').replace(/_/g,'-');
    return gbT(key, String(type||'other'));
}
function statusLabel(status){
    var value=String(status||'').toLowerCase();
    var key=value==='verified'?'valid':value;
    return gbT('kyc-mvp-status-'+key, value||'—');
}
function shortDate(value){
    if(!value) return '—';
    var date=new Date(value);
    if(isNaN(date.getTime())) return String(value);
    try{return date.toLocaleDateString();}catch(e){return String(value).slice(0,10);}
}

function renderSignatures(){
    var tbody=document.getElementById('kyc-signatures-tbody');
    if(!tbody)return;
    if(signatures.length===0){
        renderEmptyState(tbody,{
            titleKey:'kyc-no-signatures',
            titleFallback:'No documents awaiting signature'
        });
        return;
    }
    tbody.innerHTML=signatures.map(function(s){
        var id = escapeHtml(String(s.id == null ? '' : s.id));
        var status=String(s.status||'pending').toLowerCase();
        var badgeClass=status==='signed'?'verified':status==='declined'?'failed':'pending';
        var action=status==='pending'
            ? '<button type="button" class="kyc-btn kyc-btn-primary" data-kyc-action="open-signature" data-kyc-id="'+id+'">'+escapeHtml(gbT('kyc-mvp-sign','Sign'))+'</button>'
            : '<span class="kyc-badge '+badgeClass+'">'+escapeHtml(statusLabel(status))+'</span>';
        return '<tr>'
            +'<td>'+escapeHtml(s.document_name||'')+'</td>'
            +'<td><span class="kyc-badge active">'+escapeHtml(docTypeLabel(s.document_type))+'</span></td>'
            +'<td>'+escapeHtml(shortDate(s.requested_at||s.created_at))+'</td>'
            +'<td>'+escapeHtml(s.signer_name||s.signer||s.signer_email||'')+'</td>'
            +'<td>'+action+'</td>'
            +'</tr>';
    }).join('');
}

function renderCertificates(){
    var grid=document.getElementById('kyc-certificates-grid');
    if(!grid)return;
    if(certificates.length===0){
        renderEmptyState(grid,{
            icon:'files',
            titleKey:'kyc-no-certificates',
            titleFallback:'No digital certificates found'
        });
        return;
    }
    grid.innerHTML=certificates.map(function(c){
        var expires=c.valid_until||c.expiry_date||'';
        var status=String(c.status||'valid').toLowerCase();
        var expired=new Date(expires)<new Date();
        var badgeClass=status==='revoked'||expired?'failed':'active';
        var badgeLabel=status==='revoked'?statusLabel('revoked'):expired?statusLabel('expired'):statusLabel(status);
        var id = escapeHtml(String(c.id == null ? '' : c.id));
        var issued=c.valid_from||c.issued_date||'';
        return '<div class="kyc-card">'
            +'<div class="kyc-card-header"><span class="kyc-card-title">'+escapeHtml(c.subject||c.name||'')+'</span><span class="kyc-badge '+badgeClass+'">'+escapeHtml(badgeLabel)+'</span></div>'
            +'<div class="kyc-card-body">'
            +'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('kyc-mvp-issuer','Issuer'))+'</span><span>'+escapeHtml(c.issuer||'')+'</span></div>'
            +'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('kyc-mvp-serial','Serial'))+'</span><span>'+escapeHtml(c.serial||'')+'</span></div>'
            +'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('kyc-mvp-issued','Issued'))+'</span><span>'+escapeHtml(shortDate(issued))+'</span></div>'
            +'<div class="kyc-card-row"><span class="label">'+escapeHtml(gbT('kyc-mvp-valid-until','Valid until'))+'</span><span>'+escapeHtml(shortDate(expires))+'</span></div>'
            +'</div>'
            +'<div class="kyc-card-actions">'
            +'<button type="button" class="kyc-btn" data-kyc-action="verify-cert" data-kyc-id="'+id+'">'+escapeHtml(gbT('kyc-mvp-verify','Verify'))+'</button>'
            +(status!=='revoked'?'<button type="button" class="kyc-btn kyc-btn-danger" data-kyc-action="revoke-cert" data-kyc-id="'+id+'">'+escapeHtml(gbT('kyc-mvp-revoke','Revoke'))+'</button>':'')
            +'<button type="button" class="kyc-btn kyc-btn-primary" data-kyc-action="renew-modal" data-kyc-id="'+id+'">'+escapeHtml(gbT('kyc-action-renew','Renew'))+'</button>'
            +'</div></div>';
    }).join('');
}

async function showDecisionHistory(id){
    if (window.GBKycReview && typeof window.GBKycReview.history === 'function') {
        return window.GBKycReview.history(id, apiCall);
    }
    var data=await apiCall('/api/kyc/verifications/'+encodeURIComponent(id)+'/decisions');
    if(!data) return;
    var list=Array.isArray(data)?data:[];
    var lines=list.map(function(d){
        var when=d.decided_at?new Date(d.decided_at).toLocaleString():'';
        var actor=d.actor_name||d.actor||'—';
        var reason=d.reason?(' — '+d.reason):'';
        return when+' · '+actor+' · '+d.from_status+' → '+d.to_status+reason;
    });
    var body=lines.length?lines.join('\n'):gbT('xrm-kyc-history-empty','No decisions recorded for this case.');
    if(window.GBModal && typeof window.GBModal.alert==='function'){
        window.GBModal.alert(body, gbT('xrm-kyc-history','Decision history'));
    } else if(window.GBToasts && typeof window.GBToasts.show==='function'){
        window.GBToasts.show(gbT('xrm-kyc-history','Decision history'), body, 'info');
    } else {
        showFeedback(body,'info');
    }
}

async function loadVerifications(){
    var grid=document.getElementById('verifications-grid');
    renderLoadingState(grid,'cards');
    var result=await apiDetailed('/api/kyc/verifications');
    if(!result.ok){
        verifications=[];updateStats();
        if(result.status===401||result.status===403) renderDeniedState(grid,loadVerifications,'cards');
        else renderErrorState(grid,loadVerifications,'cards');
        return;
    }
    verifications=Array.isArray(result.data)?result.data:[];updateStats();renderVerifications(undefined, { refresh: true, reliableCount: true });
}

async function loadSignatures(){
    var tbody=document.getElementById('kyc-signatures-tbody');
    renderLoadingState(tbody,'table');
    var result=await apiDetailed('/api/kyc/signatures');
    if(!result.ok){
        signatures=[];
        if(result.status===401||result.status===403) renderDeniedState(tbody,loadSignatures,'table');
        else renderErrorState(tbody,loadSignatures,'table');
        return;
    }
    signatures=Array.isArray(result.data)?result.data:[];renderSignatures();
}

async function loadCertificates(){
    var grid=document.getElementById('kyc-certificates-grid');
    renderLoadingState(grid,'cards');
    var result=await apiDetailed('/api/kyc/certificates');
    if(!result.ok){
        certificates=[];
        if(result.status===401||result.status===403) renderDeniedState(grid,loadCertificates,'cards');
        else renderErrorState(grid,loadCertificates,'cards');
        return;
    }
    certificates=Array.isArray(result.data)?result.data:[];renderCertificates();
}

function confirmDecision(message, onConfirm){
    if(window.GBModal && typeof window.GBModal.confirm==='function'){ window.GBModal.confirm(message, onConfirm); return; }
    showFeedback(gbT('app-service-unavailable','Service unavailable'),'error');
}

async function verifyUser(id){
    confirmDecision(gbT('xrm-kyc-confirm-approve','Approve this KYC case? The decision is recorded on the customer timeline.'), async function(){
        var data=await apiCall('/api/kyc/verifications/'+id+'/verify',{
            method:'POST',
            headers:{'Content-Type':'application/json'},
            body:JSON.stringify({confirmed:true})
        });
        if(data){showFeedback(gbT('xrm-kyc-approved','User approved'),'success');}
        loadVerifications();
    });
}

async function rejectUser(id){
    var message=gbT('xrm-kyc-reason-prompt','Reason for rejecting this KYC case:');
    function submit(reason){
        var value=String(reason==null?'':reason).trim();
        if(!value){ showFeedback(gbT('xrm-kyc-reason-required','A rejection needs a reason.'),'error'); return; }
        apiCall('/api/kyc/verifications/'+id+'/reject',{
            method:'POST',
            headers:{'Content-Type':'application/json'},
            body:JSON.stringify({confirmed:true,reason:value})
        }).then(function(data){
            if(data){showFeedback(gbT('xrm-kyc-rejected','User rejected'),'success');}
            loadVerifications();
        });
    }
    if(window.GBModal && typeof window.GBModal.prompt==='function'){ window.GBModal.prompt(message,'',submit); return; }
    showFeedback(gbT('app-service-unavailable','Service unavailable'),'error');
}

var signaturePad=null;

function getSignaturePad(){
    if(signaturePad) return signaturePad;
    if(!window.KYCSignature) return null;
    signaturePad=window.KYCSignature.init({
        feedback:showFeedback,
        submit:function(payload){
            return apiCall('/api/kyc/signatures/'+encodeURIComponent(String(payload.id))+'/sign',{
                method:'POST',
                headers:{'Content-Type':'application/json'},
                body:JSON.stringify({
                    signature:payload.signature,
                    method:payload.method,
                    document_revision:payload.revision,
                    reviewed:payload.reviewed===true
                })
            });
        },
        onSigned:function(){
            showFeedback(gbT('kyc-signature-status-submitted','Signature submitted successfully.'),'success');
            selectedSignDoc=null;
            loadSignatures();
        }
    });
    return signaturePad;
}

function findSignature(docId){
    var wanted=String(docId);
    for(var i=0;i<signatures.length;i+=1){
        var candidate=signatures[i];
        if(candidate && String(candidate.id)===wanted) return candidate;
    }
    return null;
}

function openSignaturePad(docId){
    selectedSignDoc=docId;
    var pad=getSignaturePad();
    if(!pad){
        showFeedback(gbT('kyc-signature-no-document','No document is selected. Choose a document awaiting signature.'),'error');
        return;
    }
    pad.open(findSignature(docId)||{id:docId});
}

function clearSignature(){
    var pad=getSignaturePad();
    if(pad) pad.clear();
}

function undoSignature(){
    var pad=getSignaturePad();
    if(pad) pad.undo();
}

function cancelSigning(){
    var pad=getSignaturePad();
    if(pad) pad.cancel();
}

function submitSignature(){
    var pad=getSignaturePad();
    if(!pad){ showFeedback(gbT('kyc-signature-no-document','No document is selected. Choose a document awaiting signature.'),'error'); return; }
    pad.requestReview();
}

function showRenewModal(certId){
    var input=document.getElementById('renew-cert-id');
    if(input)input.value=certId;
    showModal('renew-modal');
}

async function renewCertificate(){
    var certId=document.getElementById('renew-cert-id').value;
    var validity=document.getElementById('renew-validity').value;
    var result=await apiDetailed('/api/kyc/certificates/'+encodeURIComponent(certId)+'/renew',{
        method:'POST',
        headers:{'Content-Type':'application/json'},
        body:JSON.stringify({validity_days:parseInt(validity,10)})
    });
    if(result.status===403) return;
    if(result.ok && result.data){
        hideModal('renew-modal');
        showFeedback(gbT('kyc-mvp-certificate-renewed','Certificate renewed.'),'success');
        loadCertificates();
    } else {
        showFeedback(gbT('kyc-mvp-certificate-renew-failed','Could not renew the certificate.'),'error');
        loadCertificates();
    }
}

function showModal(id){
    var host=document.querySelector('#'+id+' [data-kyc-feedback]');
    if(host) host.textContent='';
    return kit.showModal(id, {className:'visible'});
}
function hideModal(id){ return kit.hideModal(id, {className:'visible'}); }

function bindDelegated(){
    var root = document.querySelector('[data-gb-app="kyc"]') || document;
    if (root.__kycBound) return;
    root.__kycBound = true;
    root.addEventListener('click', handleClick);
    if(root!==document){
        document.querySelectorAll('.kyc-modal-overlay').forEach(function(modal){
            if(!root.contains(modal)) modal.addEventListener('click', handleClick);
        });
    }
    function handleClick(e){
        var tab = e.target.closest('.kyc-tabs [data-tab]');
        if (tab) { switchTab(tab.getAttribute('data-tab') || 'verifications', tab); return; }
        var btn = e.target.closest('[data-kyc-action]');
        if (!btn) return;
        var action = btn.getAttribute('data-kyc-action');
        var id = btn.getAttribute('data-kyc-id');
        if (window.GBKycMvp && typeof window.GBKycMvp.handleAction === 'function' && window.GBKycMvp.handleAction(action, id)) return;
        if (action === 'history') showDecisionHistory(id);
        else if (action === 'verify') verifyUser(id);
        else if (action === 'reject') rejectUser(id);
        else if (action === 'open-signature') openSignaturePad(id);
        else if (action === 'renew-modal') showRenewModal(id);
        else if (action === 'refresh-all') loadAll();
        else if (action === 'refresh-signatures') loadSignatures();
        else if (action === 'undo-signature') undoSignature();
        else if (action === 'clear-signature') clearSignature();
        else if (action === 'cancel-signing') cancelSigning();
        else if (action === 'submit-signature') submitSignature();
        else if (action === 'hide-modal') hideModal(btn.getAttribute('data-kyc-modal') || 'renew-modal');
        else if (action === 'renew-cert') renewCertificate();
    }
    document.addEventListener('keydown', function(e){
        var tab = e.target.closest('.kyc-tabs [role="tab"]');
        if (!tab) return;
        var tabs = Array.prototype.slice.call(document.querySelectorAll('.kyc-tabs [role="tab"]'));
        var idx = tabs.indexOf(tab);
        if (idx === -1) return;
        var next = null;
        if (e.key === 'ArrowRight') next = tabs[(idx + 1) % tabs.length];
        else if (e.key === 'ArrowLeft') next = tabs[(idx - 1 + tabs.length) % tabs.length];
        else if (e.key === 'Home') next = tabs[0];
        else if (e.key === 'End') next = tabs[tabs.length - 1];
        if (next) {
            e.preventDefault();
            var nextTab = next.getAttribute('data-tab');
            switchTab(nextTab, next);
            next.focus();
        }
    });
}

function loadAll(){loadVerifications();loadSignatures();loadCertificates()}

function init(){
    bindDelegated();
    getSignaturePad();
    var tabs = Array.prototype.slice.call(document.querySelectorAll('.kyc-tabs [role="tab"]'));
    var active = tabs.filter(function(t){ return t.classList.contains('active') || t.getAttribute('aria-selected') === 'true'; })[0] || tabs[0];
    if (active) switchTab(active.getAttribute('data-tab') || 'verifications', active);
    loadAll();
}

window._kyc={switchTab:switchTab,verifyUser:verifyUser,rejectUser:rejectUser,openSignaturePad:openSignaturePad,clearSignature:clearSignature,undoSignature:undoSignature,cancelSigning:cancelSigning,submitSignature:submitSignature,showRenewModal:showRenewModal,renewCertificate:renewCertificate,showModal:showModal,hideModal:hideModal,loadVerifications:loadVerifications,loadSignatures:loadSignatures,loadCertificates:loadCertificates,renderVerifications:renderVerifications,renderSignatures:renderSignatures,renderCertificates:renderCertificates,loadAll:loadAll,getVerifications:function(){return verifications;},apiCall:apiCall,apiDetailed:apiDetailed,showFeedback:showFeedback};
if(document.readyState==='loading') document.addEventListener('DOMContentLoaded',init,{once:true});
else init();
})();

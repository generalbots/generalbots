if (window.GBAppLifecycle) GBAppLifecycle.begin("o365");
(function(){
var state={sharepointSites:[],calendarEvents:[],onedriveFiles:[],teams:[],services:{},servicesLoaded:false,currentTab:'sharepoint',currentFolder:'root',folderStack:[{id:'root',name:'Root'}],status:{},errors:{},focusAfterLoadId:null,folderReadSeq:0};
var TAB_NAMES={sharepoint:'SharePoint',calendar:'Calendar',onedrive:'Drive',teams:'Teams'};

function setTabStatus(tab,status){
    state.status[tab]=state.status[tab]||{};
    state.status[tab].status=status;
    renderConnBar(tab);
}
function statusCopy(status){ return window.O365Status ? window.O365Status.copy(status) : status; }
function renderConnBar(tab){ if(window.O365Status) window.O365Status.renderBar(state,tab); }
function clearCached(){
    state.sharepointSites=[]; state.calendarEvents=[]; state.onedriveFiles=[]; state.teams=[];
    state.services={}; state.servicesLoaded=false; state.status={}; state.errors={};
    state.currentFolder='root'; state.folderStack=[{id:'root',name:'Root'}];
    applySyncSettings(); renderSettings({});
    ['sharepoint','calendar','onedrive','teams'].forEach(function(tab){renderConnBar(tab)});
    updateStats();
}
var kit=window.GBAppKit;
function escapeHtml(value){ return kit.escapeHtml(value); }
function showFeedback(msg,type){
    var inline=document.getElementById('o365-feedback');
    if(inline){
        inline.textContent=String(msg==null?'':msg);
        inline.className='o365-feedback'+(type==='error'||type==='danger'?' is-error':(type==='success'?' is-success':''));
    }
    return kit.showFeedback('o365', msg, type);
}
function t(key,fallback,params){
    if(window.O365Net) return window.O365Net.t(key,fallback,params);
    var value = typeof window.gbT==='function' ? window.gbT(key, fallback, params||{}) : fallback;
    if(value==null||value===key) value=fallback==null?key:String(fallback);
    if(params&&typeof params==='object'){
        Object.keys(params).forEach(function(name){
            var escaped=String(name).replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
            value=String(value).replace(new RegExp('\\{\\s*\\$?\\s*'+escaped+'\\s*\\}','g'),function(){return params[name]==null?'':String(params[name]);});
        });
    }
    return String(value);
}
function cssAttr(value){ return window.CSS && typeof window.CSS.escape === 'function' ? window.CSS.escape(String(value||'')) : String(value||'').replace(/"/g,'\\"'); }

function errorText(result){
    if(result && result.status===401) return t('o365-error-auth','Your session has expired. Sign in again.');
    if(result && result.status===403) return t('o365-error-denied','You do not have permission to do that.');
    return t('o365-status-error','Could not load');
}
function showApiError(result){
    if(result && result.status===501){ showFeedback(t('o365-not-configured','Microsoft 365 is not configured for this deployment yet.'),'error'); return; }
    if(result && (result.status===401 || result.status===403)){ showFeedback(errorText(result),'error'); return; }
    showFeedback(t('app-kit-api-error','API error')+': '+(result && (result.error||result.message) || 'HTTP'),'error');
}
async function apiRequest(url,options){
    if(window.O365Net) return window.O365Net.request(url,options);
    try {
        var data = await kit.apiCall('o365', url, options);
        return {ok:data!==null&&data!==undefined,status:data===null||data===undefined?500:200,data:data,error:''};
    } catch(error) {
        var match=/HTTP\s+(\d+)/.exec(error&&error.message?error.message:'');
        return {ok:false,status:match?parseInt(match[1],10):0,data:null,error:error&&error.message?error.message:String(error)};
    }
}
async function apiCall(url,options){
    var result=await apiRequest(url,options);
    if(result.ok) return result.data;
    showApiError(result);
    return null;
}
function csrfHeader(){
    var headers={};
    try {
        if(window.O365Net && typeof window.O365Net.csrfToken==='function'){
            var token=window.O365Net.csrfToken();
            if(token) headers['X-CSRF-Token']=token;
        } else if(window.GBSecurity && typeof window.GBSecurity.getCsrfToken==='function'){
            var csrf=window.GBSecurity.getCsrfToken();
            if(csrf) headers['X-CSRF-Token']=csrf;
        } else {
            var match=String(document.cookie||'').match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if(match) headers['X-CSRF-Token']=decodeURIComponent(match[1]);
        }
    } catch(e) { /* cookie unavailable */ }
    return headers;
}

function switchTab(tab,btn){
    state.currentTab=tab;
    kit.switchTab(tab, btn, {tabSelector:'.o365-tabs [role="tab"], .o365-tabs .o365-tab',panelSelector:'.o365-panel'});
}
function updateStats(){
    function valueFor(tab,count){ return window.O365Status ? window.O365Status.statValue(state,tab,count) : String(count); }
    var values={'stat-sites':valueFor('sharepoint',state.sharepointSites.length),'stat-events':valueFor('calendar',state.calendarEvents.length),'stat-files':valueFor('onedrive',state.onedriveFiles.length),'stat-teams':valueFor('teams',state.teams.length)};
    if(window.GBAppKit&&window.GBAppKit.setStatValues)window.GBAppKit.setStatValues(values);
    else Object.keys(values).forEach(function(id){var el=document.getElementById(id);if(el)el.textContent=values[id]});
    var filesLabel=document.getElementById('stat-files-label');
    if(filesLabel)filesLabel.textContent=t('o365-stat-drive-files','Drive Files');
}
function emptyState(iconName,title,desc,refreshScope,errorResult){
    var retry='<button type="button" class="o365-btn" data-o365-refresh="'+escapeHtml(refreshScope)+'">'+escapeHtml(t('o365-retry','Try again'))+'</button>';
    var seed='<button type="button" class="o365-btn" data-o365-action="seed-fixtures">'+escapeHtml(t('o365-load-sample-data','Load sample data'))+'</button>';
    var heading=errorResult?errorText(errorResult):title;
    var body=errorResult?escapeHtml(t('o365-error-desc','The request failed. Check the connection and try again.')):escapeHtml(desc);
    return '<div class="o365-empty"><div class="o365-empty-icon" aria-hidden="true">'+(window.GBIcons ? window.GBIcons.html(iconName, 34) : '')+'</div>'
        +'<h3>'+escapeHtml(heading)+'</h3><p>'+body+'</p>'
        +'<div class="o365-empty-actions">'+(errorResult?retry:(refreshScope===false?'':seed))+'</div></div>';
}
function renderSharePoint(){
    var grid=document.getElementById('sharepoint-grid');
    if(!grid)return;
    if(state.errors.sharepoint){grid.innerHTML=emptyState('folder','', '', 'sharepoint', state.errors.sharepoint);return}
    if(state.sharepointSites.length===0){grid.innerHTML=emptyState('folder',t('o365-empty-sp-title','No SP Sites'),t('o365-empty-sp-desc','Connect your o365 account to access SP'),'sharepoint',null);return}
    grid.innerHTML=state.sharepointSites.map(function(s){
        return '<div class="o365-card">'
            +'<div class="o365-card-header"><span class="o365-card-icon" aria-hidden="true">'+(window.GBIcons ? window.GBIcons.html("folder", 18) : '')+'</span><span class="o365-card-title">'+escapeHtml(s.site_name||s.name||'')+'</span></div>'
            +'<div class="o365-card-body">'
            +(s.title?'<div class="o365-card-row"><span class="label">'+escapeHtml(t('o365-col-item','Item'))+'</span><span>'+escapeHtml(s.title)+'</span></div>':'')
            +'<div class="o365-card-row"><span class="label">'+escapeHtml(t('o365-col-list','List'))+'</span><span style="font-size: var(--id-text-xs)">'+escapeHtml(s.list_name||'')+'</span></div>'
            +'<div class="o365-card-row"><span class="label">'+escapeHtml(t('o365-col-items','Items'))+'</span><span>'+escapeHtml(String(s.item_count||0))+'</span></div>'
            +'<div class="o365-card-row"><span class="label">'+escapeHtml(t('o365-col-last-modified','Last Modified'))+'</span><span>'+escapeHtml(s.last_modified||'')+'</span></div>'
            +'</div></div>';
    }).join('');
}
function renderCalendarError(){
    var grid=document.getElementById('calendar-grid');
    if(!grid)return;
    if(state.errors.calendar){grid.innerHTML=emptyState('calendar','','', 'calendar', state.errors.calendar);}
}
function renderOneDrive(){
    if(window.O365Drive){ window.O365Drive.render(state,{navigateFolder:navigateFolder,navigateTo:navigateTo,downloadFile:downloadFile}); }
}
function navigateFolder(folderId, folderName, parentId){
    var name = folderName || folderId;
    var parent = parentId || state.currentFolder || 'root';
    var parentIndex = state.folderStack.findIndex(function(x){ return (typeof x==="object"?x.id:x)===parent; });
    var candidate = parentIndex === -1 ? state.folderStack.slice() : state.folderStack.slice(0,parentIndex+1);
    candidate.push({id: folderId, name: name});
    loadOneDrive(folderId,candidate);
}
function navigateTo(index){
    var candidate = state.folderStack.slice(0, index+1);
    var cur = candidate[candidate.length-1];
    var id = (typeof cur==="object") ? cur.id : cur;
    state.focusAfterLoadId = id;
    loadOneDrive(id,candidate);
}
function downloadFile(fileId, fileName){
    showFeedback(t('o365-download-starting','Starting download...'),'success');
    return kit.download('o365', '/api/o365/onedrive/download/'+fileId, fileName || ('o365-file-'+fileId));
}

async function loadSharePoint(){
    setTabStatus('sharepoint','loading'); updateStats();
    var result=await apiRequest('/api/o365/sharepoint');
    if(result.ok){delete state.errors.sharepoint;state.sharepointSites=Array.isArray(result.data)?result.data:[];setTabStatus('sharepoint','loaded')}
    else{state.errors.sharepoint=result;state.sharepointSites=[];setTabStatus('sharepoint','error')}
    updateStats();renderSharePoint();
}
async function loadTeams(){
    setTabStatus('teams','loading'); updateStats();
    var result=await apiRequest('/api/o365/teams');
    if(result.ok){state.teams=Array.isArray(result.data)?result.data:[];setTabStatus('teams','loaded')}
    else{state.teams=[];setTabStatus('teams','error')}
    updateStats();
}
async function loadCalendar(){
    setTabStatus('calendar','loading'); updateStats();
    var result=await apiRequest('/api/o365/calendar');
    if(result.ok){delete state.errors.calendar;state.calendarEvents=Array.isArray(result.data)?result.data:[];setTabStatus('calendar','loaded')}
    else{state.errors.calendar=result;state.calendarEvents=[];setTabStatus('calendar','error')}
    updateStats();
    if(window.O365Calendar) window.O365Calendar.render(state); else renderCalendarError();
}
async function loadOneDrive(folderId,candidateStack){
    var readSeq=++state.folderReadSeq;
    var requestedId=folderId||'root';
    var url='/api/o365/onedrive';
    if(requestedId&&requestedId!=='root')url+='?folder='+encodeURIComponent(requestedId);
    setTabStatus('onedrive','loading'); updateStats();
    var result=await apiRequest(url);
    if(readSeq!==state.folderReadSeq)return;
    if(result.ok){
        delete state.errors.onedrive;
        state.onedriveFiles=Array.isArray(result.data)?result.data:[];
        state.currentFolder=requestedId;
        if(candidateStack)state.folderStack=candidateStack;
        setTabStatus('onedrive','loaded');
    } else {state.errors.onedrive=result;state.onedriveFiles=[];setTabStatus('onedrive','error');}
    updateStats();renderOneDrive();
}
var serviceReadSeq=0,settingsReadSeq=0;
async function loadServices(){
    var readSeq=++serviceReadSeq;
    var result=await apiRequest('/api/o365/services');
    if(readSeq!==serviceReadSeq)return;
    state.services={};
    if(result.ok&&result.data&&Array.isArray(result.data.services)){
        result.data.services.forEach(function(s){if(s&&s.service)state.services[s.service]=s});
        state.servicesLoaded=true;
    } else { state.servicesLoaded=false; if(!result.ok) showApiError(result); }
    ['sharepoint','calendar','onedrive','teams'].forEach(function(tab){renderConnBar(tab)});
    if(window.O365Status)window.O365Status.renderServices(state,'settings-services');
    applySyncSettings(); updateStats();
}
function syncHintText(service){
    if(!service) return t('o365-sync-state-unknown','Connection status is unavailable.');
    if(service.state==='not_configured') return t('o365-not-configured-hint','No Microsoft OAuth client is registered for this deployment. Ask an administrator.');
    if(service.state==='not_connected') return t('o365-connect-hint','Connect the Microsoft account in Settings to sync this service.');
    if(service.state==='error'||service.state==='reconnect_required') return t('o365-sync-error-hint','The last sync did not finish. Try again, or reconnect the account.');
    if(service.state==='connected') return t('o365-sync-ready','Ready to sync this service.');
    return '';
}
function applySyncSettings(){
    var drive=state.services.onedrive||null;
    var driveSel=document.getElementById('sync-onedrive');
    var syncBtn=document.querySelector('[data-gb-app="o365"] [data-o365-action="sync-now"]');
    var canSync=drive&&(drive.state==='connected'||drive.state==='error');
    if(syncBtn)syncBtn.disabled=!canSync;
    var hint=document.getElementById('sync-onedrive-hint');
    if(hint)hint.textContent=state.servicesLoaded?syncHintText(drive):t('o365-status-unknown','Status unavailable');
    if(!driveSel)return;
    driveSel.disabled=!canSync;
    if(!canSync||!drive.sync_minutes)return;
    var wanted=String(drive.sync_minutes);
    if(Array.from(driveSel.options).some(function(option){return option.value===wanted}))driveSel.value=wanted;
}
async function loadSettings(){
    var readSeq=++settingsReadSeq;
    var result=await kit.apiCallDetailed('o365','/api/o365/settings');
    if(readSeq===settingsReadSeq&&result.ok)renderSettings(result.data||{});
}
function renderSettings(data){
    var accountEl=document.getElementById('settings-account');
    var badgeEl=document.getElementById('settings-status'), syncEl=document.getElementById('settings-sync');
    var connected=!!data.connected;
    var disconnect=document.querySelector('[data-gb-app="o365"] [data-o365-action="disconnect"]');
    if(disconnect)disconnect.disabled=!connected;
    if(accountEl)accountEl.textContent=connected?(data.account||'o365'):t('oauth-not-connected','Not connected');
    if(badgeEl){
        badgeEl.textContent=connected?t('o365-status-connected','Connected'):t('o365-status-not-connected','Not connected');
        badgeEl.className='o365-badge '+(connected?'o365-badge-connected':'o365-badge-disconnected');
        badgeEl.style.display=connected?'inline-block':'none';
    }
    if(syncEl)syncEl.textContent=data.last_sync?gbFormatDateTime(new Date(data.last_sync)):t('o365-never','Never');
}
async function syncNow(){
    showFeedback(t('o365-syncing','Syncing…'),'success');
    var data=await apiCall('/api/o365/sync',{method:'POST'});
    if(!data||data.error){
        showFeedback(t('o365-sync-failed','Sync did not complete. Check the connection and try again.'),'error');
    }else{ showFeedback(t('o365-sync-complete','Sync complete.'),'success'); }
    loadServices(); loadSettings(); loadOneDrive(state.currentFolder||'root');
}
async function updateSync(type,frequency){
    var data=await apiCall('/api/o365/settings/sync',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({type:type,frequency:parseInt(frequency)})});
    if(!data||data.applied===false){
        showFeedback(t('o365-sync-setting-not-applied','This setting is not available for this service.'),'error');
    }else{ showFeedback(t('o365-sync-frequency-updated','Sync frequency updated.'),'success'); }
    loadServices();
}
async function connectAccount(){
    showFeedback(t('o365-connecting', 'Connecting to o365...'),'success');
    if(window.O365Net){
        var result=await window.O365Net.request('/api/o365/connect',{method:'POST'});
        if(!result.ok){
            if(result.status===501||/oauth client/i.test(result.message||'')){
                showFeedback(t('o365-not-configured','Microsoft 365 is not configured for this deployment yet.'),'error');
            }else if(result.status===403||result.status===401){
                showFeedback(errorText(result),'error');
            }else{
                showFeedback(t('app-kit-api-error','API error')+': '+(result.error||('HTTP '+result.status)),'error');
            }
            return;
        }
        var payload=result.data||{};
        if(payload.authorize_url){
            showFeedback(t('o365-redirecting','Redirecting to Microsoft to authorize…'),'success');
            window.location.assign(payload.authorize_url); return;
        }
        if(payload.connected){ clearCached(); loadAll(); return; }
        showFeedback(t('o365-not-configured','Microsoft 365 is not configured for this deployment yet.'),'error');
        return;
    }
    var data = null;
    try {
        var response = await kit.apiRaw('/api/o365/connect',{method:'POST',headers:csrfHeader()});
        data = await response.json();
    } catch (error) {
        var status = error && error.status ? error.status : (/HTTP\s+(\d+)/.exec(error && error.message ? error.message : '')||[])[1];
        if(String(status)==='501'||String(status)==='403'){
            showFeedback(t(status==='403'?'o365-error-denied':'o365-not-configured', status==='403'?'You do not have permission to do that.':'Microsoft 365 is not configured for this deployment yet.'),'error');
        } else {
            showFeedback(t('app-kit-api-error','API error') + ': '+((error && error.message) || 'HTTP'),'error');
        }
        return;
    }
    if(!data){ showFeedback(t('o365-not-configured','Microsoft 365 is not configured for this deployment yet.'),'error'); return; }
    if(data.authorize_url){
        showFeedback(t('o365-redirecting','Redirecting to Microsoft to authorize…'),'success');
        window.location.assign(data.authorize_url); return;
    }
    if(data.connected){ clearCached(); loadAll(); return; }
    showFeedback(t('o365-not-configured','Microsoft 365 is not configured for this deployment yet.'),'error');
}
function disconnectAccount(){
    GBModal.confirm(t('o365-disconnect-confirm','Disconnect o365 account?'), async function(){
    var data=await apiCall('/api/o365/disconnect',{method:'POST'});
    if(!data) return;
    clearCached();
    showFeedback(t('o365-disconnect-done','Account disconnected'),'success');
    loadAll();
    });
}
async function seedFixtures(){
    var statusEl=document.getElementById('sample-data-status');
    function setStatus(message,isError){ if(statusEl){statusEl.textContent=message||'';statusEl.className=isError?'o365-settings-desc is-error':'o365-settings-desc';} }
    setStatus(t('o365-sample-loading','Loading sample data…'),false);
    showFeedback(t('o365-sample-loading','Loading sample data…'),'success');
    var result=await apiRequest('/api/o365/fixtures/seed',{method:'POST'});
    if(result.ok&&result.data){
        var totals=result.data.totals||{};
        var done=t('o365-sample-loaded','Sample data ready: {sp} SP items, {events} events, {files} Drive files.',{sp:totals.sharepoint_items||0,events:totals.calendar_events||0,files:totals.drive_files||0});
        setStatus(t('o365-sample-ready-short','Sample data ready.'),false);
        showFeedback(done,'success');
        loadAll();
    } else {
        var message=result.status===403?t('o365-error-denied','You do not have permission to do that.'):t('o365-sample-load-failed','Could not load sample data.');
        setStatus(message,true); showFeedback(message,'error');
    }
}
function showModal(id){ return kit.showModal(id); }
function hideModal(id){ return kit.hideModal(id); }
function bindDelegated(){
    var root = document.querySelector('[data-gb-app="o365"]') || document;
    if (root.__o365Bound) return;
    root.__o365Bound = true;
    root.addEventListener('click', function(e){
        var tab = e.target.closest('.o365-tabs [data-tab]');
        if (tab) { switchTab(tab.getAttribute('data-tab'), tab); return; }
        var refresh = e.target.closest('[data-o365-refresh]');
        if (refresh) {
            var scope = refresh.getAttribute('data-o365-refresh');
            if (scope === 'sharepoint') loadSharePoint();
            else if (scope === 'calendar') loadCalendar();
            else if (scope === 'onedrive') loadOneDrive(state.currentFolder || 'root');
            else if (scope === 'teams') loadTeams();
            return;
        }
        var btn = e.target.closest('[data-o365-action]');
        if (!btn) return;
        var action = btn.getAttribute('data-o365-action');
        if (action === 'load-all') loadAll();
        else if (action === 'setup-help') openSetupHelp();
        else if (action === 'sync-now') syncNow();
        else if (action === 'connect') connectAccount();
        else if (action === 'disconnect') disconnectAccount();
        else if (action === 'seed-fixtures') seedFixtures();
        else if (action === 'open-event-form') { if(window.O365Calendar) window.O365Calendar.openForm(); }
        else if (action === 'cancel-event-form') { if(window.O365Calendar) window.O365Calendar.closeForm(); }
        else if (action === 'hide-modal') hideModal(btn.getAttribute('data-o365-modal'));
    });
    root.addEventListener('change', function(e){
        var sel = e.target.closest('[data-o365-sync]');
        if (sel) updateSync(sel.getAttribute('data-o365-sync'), sel.value);
    });
    document.addEventListener('keydown', function(e){
        var tab = e.target.closest('.o365-tabs [data-tab]');
        if (!tab) return;
        var tabs = Array.prototype.slice.call(document.querySelectorAll('.o365-tabs [data-tab]'));
        var idx = tabs.indexOf(tab);
        if (idx === -1) return;
        var next = null;
        if (e.key === 'ArrowRight') next = tabs[(idx + 1) % tabs.length];
        else if (e.key === 'ArrowLeft') next = tabs[(idx - 1 + tabs.length) % tabs.length];
        else if (e.key === 'Home') next = tabs[0];
        else if (e.key === 'End') next = tabs[tabs.length - 1];
        if (next) { e.preventDefault(); switchTab(next.getAttribute('data-tab'), next); next.focus(); }
    });
}
function openSetupHelp(){
    var tab = state.currentTab || 'sharepoint';
    var service = state.services[tab] || null;
    var status = service ? service.state : (state.status[tab] || {}).status;
    var name = TAB_NAMES[tab] || tab;
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== 'function') {
        showFeedback(t('o365-chat-unavailable','Chat is not available here. Open Chat from the desktop for setup help.'), 'error');
        return;
    }
    window.GBEntityChat.open({
        app: 'o365',
        title: t('o365-setup-title', 'Help me set up this service'),
        question: t('o365-setup-question', 'Help me set up this service and understand its permissions.'),
        context: { label: t('o365-setup-context', '{service} · {status}', {service: name, status: statusCopy(status)}) },
        resolve: function () { return { allowed: !!document.querySelector('[data-gb-app="o365"]') }; }
    });
}
function loadAll(){loadServices();loadSharePoint();loadCalendar();loadOneDrive('root');loadTeams();loadSettings()}
function init(){
    bindDelegated();
    var tabs = Array.prototype.slice.call(document.querySelectorAll('.o365-tabs [data-tab]'));
    var active = tabs.filter(function(t){ return t.classList.contains('active') || t.getAttribute('aria-selected') === 'true'; })[0] || tabs[0];
    if (active) switchTab(active.getAttribute('data-tab') || 'sharepoint', active);
    ['sharepoint','calendar','onedrive','teams'].forEach(function(tab){renderConnBar(tab)});
    updateStats();
    loadAll();
}
window._o365={switchTab:switchTab,navigateFolder:navigateFolder,navigateTo:navigateTo,downloadFile:downloadFile,syncNow:syncNow,updateSync:updateSync,connectAccount:connectAccount,disconnectAccount:disconnectAccount,seedFixtures:seedFixtures,showModal:showModal,hideModal:hideModal,loadAll:loadAll,refreshCalendar:function(){loadCalendar();loadServices();loadSettings();}};
init();
})();

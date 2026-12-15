if (window.GBAppLifecycle) GBAppLifecycle.begin("o365");
(function(){
var state={sharepointSites:[],calendarEvents:[],onedriveFiles:[],teams:[],services:{},servicesLoaded:false,currentTab:'sharepoint',currentFolder:'root',folderStack:[{id:'root',name:'Root'}],status:{},focusAfterLoadId:null,folderReadSeq:0};
var TAB_NAMES={sharepoint:'SharePoint',calendar:'Calendar',onedrive:'Drive',teams:'Teams'};

function setTabStatus(tab,status){
    // Only the request phase. Connection and sync facts come from /services.
    state.status[tab]=state.status[tab]||{};
    state.status[tab].status=status;
    renderConnBar(tab);
}

function statusCopy(status){
    return window.O365Status ? window.O365Status.copy(status) : status;
}

function renderConnBar(tab){
    if(window.O365Status) window.O365Status.renderBar(state,tab);
}

function clearCached(){
    state.sharepointSites=[];
    state.calendarEvents=[];
    state.onedriveFiles=[];
    state.teams=[];
    state.services={};
    state.servicesLoaded=false;
    state.status={};
    ['sharepoint','calendar','onedrive','teams'].forEach(function(tab){renderConnBar(tab)});
    updateStats();
}

var kit = window.GBAppKit;
function escapeHtml(value){ return kit.escapeHtml(value); }
function showFeedback(msg,type){ return kit.showFeedback('o365', msg, type); }
function apiCall(url,options){ return kit.apiCall('o365', url, options); }
function t(key,fallback,params){ return typeof window.gbT === 'function' ? window.gbT(key, fallback, params) : fallback; }
function cssAttr(value){ return window.CSS && typeof window.CSS.escape === 'function' ? window.CSS.escape(String(value||'')) : String(value||'').replace(/"/g,'\\"'); }

function switchTab(tab,btn){
    state.currentTab=tab;
    kit.switchTab(tab, btn, {
        tabSelector: '.o365-tabs [role="tab"], .o365-tabs .o365-tab',
        panelSelector: '.o365-panel'
    });
}

function updateStats(){
    function valueFor(tab,count){
        return window.O365Status ? window.O365Status.statValue(state,tab,count) : String(count);
    }
    var values={
        'stat-sites': valueFor('sharepoint',state.sharepointSites.length),
        'stat-events': valueFor('calendar',state.calendarEvents.length),
        'stat-files': valueFor('onedrive',state.onedriveFiles.length),
        'stat-teams': valueFor('teams',state.teams.length)
    };
    if(window.GBAppKit&&window.GBAppKit.setStatValues)window.GBAppKit.setStatValues(values);
    else Object.keys(values).forEach(function(id){var el=document.getElementById(id);if(el)el.textContent=values[id]});
    var filesLabel=document.getElementById('stat-files-label');
    if(filesLabel)filesLabel.textContent=t('o365-stat-drive-files','Drive Files');
}

function renderSharePoint(){
    var grid=document.getElementById('sharepoint-grid');
    if(!grid)return;
    if(state.sharepointSites.length===0){grid.innerHTML='<div class="o365-empty"><div class="o365-empty-icon" aria-hidden="true">'+(window.GBIcons ? window.GBIcons.html("folder", 34) : "")+'</div><h3>No SP Sites</h3><p>Connect your o365 account to access SP</p></div>';return}
    grid.innerHTML=state.sharepointSites.map(function(s){
        return '<div class="o365-card">'
            +'<div class="o365-card-header"><span class="o365-card-icon" aria-hidden="true">'+(window.GBIcons ? window.GBIcons.html("folder", 18) : "")+'</span><span class="o365-card-title">'+escapeHtml(s.site_name||s.name||'')+'</span></div>'
            +'<div class="o365-card-body">'
            +'<div class="o365-card-row"><span class="label">List</span><span style="font-size: var(--id-text-xs)">'+escapeHtml(s.list_name||'')+'</span></div>'
            +'<div class="o365-card-row"><span class="label">Items</span><span>'+escapeHtml(String(s.item_count||0))+'</span></div>'
            +'<div class="o365-card-row"><span class="label">Last Modified</span><span>'+escapeHtml(s.last_modified||'')+'</span></div>'
            +'</div>'
            +'</div>';
    }).join('');
}

function renderCalendar(){
    var grid=document.getElementById('calendar-grid');
    if(!grid)return;
    if(state.calendarEvents.length===0){grid.innerHTML='<div class="o365-empty"><div class="o365-empty-icon" aria-hidden="true">'+(window.GBIcons ? window.GBIcons.html("calendar", 34) : "")+'</div><h3>No Upcoming Events</h3><p>No meetings scheduled</p></div>';return}
    grid.innerHTML=state.calendarEvents.map(function(e){
        return '<div class="o365-card">'
            +'<div class="o365-card-header"><span class="o365-card-icon" aria-hidden="true">'+(window.GBIcons ? window.GBIcons.html("calendar", 18) : "")+'</span><span class="o365-card-title">'+escapeHtml(e.subject||'')+'</span></div>'
            +'<div class="o365-card-body">'
            +'<div class="o365-card-row"><span class="label">Start</span><span>'+escapeHtml(e.start||'')+'</span></div>'
            +'<div class="o365-card-row"><span class="label">End</span><span>'+escapeHtml(e.end||'')+'</span></div>'
            +'<div class="o365-card-row"><span class="label">Location</span><span>'+escapeHtml(e.location||'Online')+'</span></div>'
            +'<div class="o365-card-row"><span class="label">Attendees</span><span>'+escapeHtml(String(e.attendees||0))+'</span></div>'
            +'</div></div>';
    }).join('');
}

function renderOneDrive(){
    var tbody=document.getElementById('onedrive-tbody');
    if(!tbody)return;
    renderBreadcrumb();
    if(state.onedriveFiles.length===0){
        var currentName = state.folderStack.length ? state.folderStack[state.folderStack.length-1].name : state.currentFolder;
        tbody.innerHTML='<tr><td colspan="5" class="o365-empty"><strong>'+escapeHtml(t('o365-empty-folder-title','Folder is empty'))+'</strong><br><span>'+escapeHtml(String(currentName||''))+'</span></td></tr>';
        return;
    }
    tbody.innerHTML=state.onedriveFiles.map(function(f){
        var isFolder=(f.type==='folder');
        var safeId = String(f.id == null ? '' : f.id);
        var safeName = String(f.name == null ? '' : f.name);
        var safeType = String(f.type == null ? 'file' : f.type).replace(/[^a-zA-Z0-9_-]/g,'');
        var nameCell = isFolder
            ? '<button type="button" class="o365-link-btn" data-o365-nav-id="'+escapeHtml(safeId)+'" data-o365-nav-name="'+escapeHtml(safeName)+'" data-o365-parent-id="'+escapeHtml(String(state.currentFolder||'root'))+'">'+escapeHtml(safeName)+'</button>'
            : '<span>'+escapeHtml(safeName)+'</span>';
        var actionCell = isFolder
            ? '<button class="o365-btn" type="button" data-o365-nav-id="'+escapeHtml(safeId)+'" data-o365-nav-name="'+escapeHtml(safeName)+'" data-o365-parent-id="'+escapeHtml(String(state.currentFolder||'root'))+'">Open</button>'
            : '<button class="o365-btn" type="button" data-o365-dl-id="'+escapeHtml(safeId)+'" data-o365-dl-name="'+escapeHtml(safeName)+'">Download</button>';
        return '<tr>'
            +'<td>'+(isFolder?((window.GBIcons ? window.GBIcons.html("folder", 14) : "") + ' '):((window.GBIcons ? window.GBIcons.html("file", 14) : "") + ' '))+nameCell+'</td>'
            +'<td><span class="o365-badge '+escapeHtml(safeType)+'">'+escapeHtml(safeType)+'</span></td>'
            +'<td>'+escapeHtml(String(f.modified||f.last_modified||''))+'</td>'
            +'<td>'+escapeHtml(String(f.size||f.size_bytes||'--'))+'</td>'
            +'<td>'+actionCell+'</td>'
            +'</tr>';
    }).join('');
    bindOneDriveActions(tbody);
    if(state.focusAfterLoadId){
        var focusId=String(state.focusAfterLoadId);
        var focusNode=tbody.querySelector('[data-o365-nav-id="'+cssAttr(focusId)+'"]');
        state.focusAfterLoadId=null;
        if(focusNode&&typeof focusNode.focus==='function')focusNode.focus();
    }
}

function bindOneDriveActions(root){
    if (!root) return;
    root.querySelectorAll('[data-o365-nav-id]').forEach(function(btn){
        btn.addEventListener('click', function(){
            navigateFolder(this.getAttribute('data-o365-nav-id') || '', this.getAttribute('data-o365-nav-name') || '', this.getAttribute('data-o365-parent-id') || state.currentFolder);
        });
    });
    root.querySelectorAll('[data-o365-dl-id]').forEach(function(btn){
        btn.addEventListener('click', function(){
            downloadFile(this.getAttribute('data-o365-dl-id') || '', this.getAttribute('data-o365-dl-name') || '');
        });
    });
}

function renderBreadcrumb(){
    var el=document.getElementById('onedrive-breadcrumb');
    if(!el)return;
    el.innerHTML=state.folderStack.map(function(f,i){
        var name = (typeof f === 'object' && f) ? (f.name || f.id || 'Folder') : String(f);
        if(i===state.folderStack.length-1)return '<span class="o365-breadcrumb-current">'+escapeHtml(String(name))+'</span>';
        return '<button type="button" class="o365-breadcrumb-item" data-o365-bc-index="'+i+'">'+escapeHtml(String(name))+'</button><span class="o365-breadcrumb-sep">/</span>';
    }).join('');
    el.querySelectorAll('[data-o365-bc-index]').forEach(function(btn){
        btn.addEventListener('click', function(){
            var idx = parseInt(this.getAttribute('data-o365-bc-index'), 10);
            if (!isNaN(idx)) navigateTo(idx);
        });
    });
}

async function loadSharePoint(){
    setTabStatus('sharepoint','loading');
    updateStats();
    var data=await apiCall('/api/o365/sharepoint');
    if(data){state.sharepointSites=Array.isArray(data)?data:[];setTabStatus('sharepoint','loaded');updateStats();renderSharePoint()}
    else{setTabStatus('sharepoint','error');updateStats()}
}

async function loadTeams(){
    setTabStatus('teams','loading');
    updateStats();
    var data=await apiCall('/api/o365/teams');
    if(data){state.teams=Array.isArray(data)?data:[];setTabStatus('teams','loaded');updateStats()}
    else{setTabStatus('teams','error');updateStats()}
}

async function loadCalendar(){
    setTabStatus('calendar','loading');
    updateStats();
    var data=await apiCall('/api/o365/calendar');
    if(data){state.calendarEvents=Array.isArray(data)?data:[];setTabStatus('calendar','loaded');updateStats();renderCalendar()}
    else{setTabStatus('calendar','error');updateStats()}
}

async function loadOneDrive(folderId,candidateStack){
    var readSeq=++state.folderReadSeq;
    var requestedId=folderId||'root';
    var url='/api/o365/onedrive';
    if(requestedId&&requestedId!=='root')url+='?folder='+encodeURIComponent(requestedId);
    setTabStatus('onedrive','loading');
    updateStats();
    var data=await apiCall(url);
    if(readSeq!==state.folderReadSeq)return;
    if(data){
        state.onedriveFiles=Array.isArray(data)?data:[];
        state.currentFolder=requestedId;
        if(candidateStack)state.folderStack=candidateStack;
        setTabStatus('onedrive','loaded');updateStats();renderOneDrive()
    } else {setTabStatus('onedrive','error');updateStats()}
}

async function loadServices(){
    var data=await apiCall('/api/o365/services');
    state.services={};
    if(data&&Array.isArray(data.services)){
        data.services.forEach(function(s){if(s&&s.service)state.services[s.service]=s});
        state.servicesLoaded=true;
    }else{
        state.servicesLoaded=false;
    }
    ['sharepoint','calendar','onedrive','teams'].forEach(function(tab){renderConnBar(tab)});
    if(window.O365Status)window.O365Status.renderServices(state,'settings-services');
    applySyncSettings();
    updateStats();
}

function applySyncSettings(){
    var drive=state.services.onedrive||null;
    var driveSel=document.getElementById('sync-onedrive');
    if(!driveSel||!drive||!drive.sync_minutes)return;
    var wanted=String(drive.sync_minutes);
    Array.prototype.forEach.call(driveSel.options||[],function(option){
        if(option.value===wanted)driveSel.value=wanted;
    });
}

async function loadSettings(){
    var data=await apiCall('/api/o365/settings');
    var accountEl=document.getElementById('settings-account');
    var badgeEl=document.getElementById('settings-status');
    var syncEl=document.getElementById('settings-sync');
    if(!data) return;
    var connected=!!data.connected;
    if(accountEl)accountEl.textContent=connected?(data.account||'o365'):t('oauth-not-connected','Not connected');
    if(badgeEl){
        badgeEl.textContent=connected?t('o365-status-connected','Connected'):t('o365-status-not-connected','Not connected');
        badgeEl.className='o365-badge '+(connected?'o365-badge-connected':'o365-badge-disconnected');
        badgeEl.style.display='inline-block';
    }
    if(syncEl)syncEl.textContent=data.last_sync?gbFormatDateTime(new Date(data.last_sync)):t('o365-never','Never');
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
    showFeedback('Starting download...','success');
    return kit.download('o365', '/api/o365/onedrive/download/'+fileId, fileName || ('o365-file-'+fileId));
}

function showCreateMeeting(){
    var modal=document.getElementById('meeting-modal');
    if(modal)modal.style.display='flex';
}

async function createMeeting(){
    var subject=document.getElementById('meeting-subject').value;
    var start=document.getElementById('meeting-start').value;
    var end=document.getElementById('meeting-end').value;
    var attendees=document.getElementById('meeting-attendees').value;
    if(!subject||!start){showFeedback('Subject and start time required','error');return}
    var data=await apiCall('/api/o365/calendar',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({subject:subject,start:start,end:end,attendees:attendees.split(',').map(function(e){return e.trim()})})});
    if(data){hideModal('meeting-modal');showFeedback('Meeting created','success');loadCalendar()}
}

async function syncNow(){
    showFeedback(t('o365-syncing','Syncing…'),'success');
    var data=await apiCall('/api/o365/sync',{method:'POST'});
    if(!data||data.error){
        showFeedback(t('o365-sync-failed',
            'Sync did not complete. Check the connection and try again.'),'error');
    }else{
        showFeedback(t('o365-sync-complete','Sync complete.'),'success');
    }
    loadServices();
    loadSettings();
    loadOneDrive(state.currentFolder||'root');
}

async function updateSync(type,frequency){
    var data=await apiCall('/api/o365/settings/sync',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({type:type,frequency:parseInt(frequency)})});
    if(!data||data.applied===false){
        showFeedback(t('o365-sync-setting-not-applied',
            'This setting is not available for this service.'),'error');
    }else{
        showFeedback(t('o365-sync-frequency-updated','Sync frequency updated.'),'success');
    }
    loadServices();
}

async function connectAccount(){
    showFeedback(t('o365-connecting', 'Connecting to o365...'),'success');
    var data = null;
    try {
        if (kit && typeof kit.apiRaw === 'function') {
            var response = await kit.apiRaw('/api/o365/connect',{method:'POST'});
            data = await response.json();
        } else {
            data = await apiCall('/api/o365/connect',{method:'POST'});
            if (!data) {
                showFeedback(t('o365-not-configured',
                    'Microsoft 365 is not configured for this deployment yet.'),'error');
                return;
            }
        }
    } catch (error) {
        // apiRaw only reports the HTTP status. A 501 is the deployment saying
        // it has no Microsoft OAuth client; any other status is a real failure.
        var status = /HTTP\s+(\d+)/.exec(error && error.message ? error.message : '');
        if (status && status[1] === '501') {
            showFeedback(t('o365-not-configured',
                'Microsoft 365 is not configured for this deployment yet.'),'error');
        } else {
            showFeedback(t('app-kit-api-error', 'API error') + ': ' +
                ((error && error.message) || 'HTTP'),'error');
        }
        return;
    }
    if(!data) {
        showFeedback(t('o365-not-configured',
            'Microsoft 365 is not configured for this deployment yet.'),'error');
        return;
    }
    if(data.authorize_url){
        showFeedback(t('o365-redirecting',
            'Redirecting to Microsoft to authorize…'),'success');
        window.location.assign(data.authorize_url);
        return;
    }
    if(data.connected){ clearCached(); loadAll(); return; }
    showFeedback(t('o365-not-configured',
        'Microsoft 365 is not configured for this deployment yet.'),'error');
}

function disconnectAccount(){
    GBModal.confirm('Disconnect o365 account?', async function(){
    var data=await apiCall('/api/o365/disconnect',{method:'POST'});
    if(!data) return;
    clearCached();
    showFeedback('Account disconnected','success');
    loadAll();
    });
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
        else if (action === 'show-create-meeting') showCreateMeeting();
        else if (action === 'sync-now') syncNow();
        else if (action === 'connect') connectAccount();
        else if (action === 'disconnect') disconnectAccount();
        else if (action === 'hide-modal') hideModal(btn.getAttribute('data-o365-modal') || 'meeting-modal');
        else if (action === 'create-meeting') createMeeting();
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
        if (next) {
            e.preventDefault();
            switchTab(next.getAttribute('data-tab'), next);
            next.focus();
        }
    });
}

function openSetupHelp(){
    var tab = state.currentTab || 'sharepoint';
    var service = state.services[tab] || null;
    var status = service ? service.state : (state.status[tab] || {}).status;
    var name = TAB_NAMES[tab] || tab;
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== 'function') {
        showFeedback(t('o365-chat-unavailable',
            'Chat is not available here. Open Chat from the desktop for setup help.'), 'error');
        return;
    }
    // Only the public tab name and a general state leave the app: never a
    // token, account detail or file content.
    window.GBEntityChat.open({
        app: 'o365',
        title: t('o365-setup-title', 'Help me set up this service'),
        question: t('o365-setup-question', 'Help me set up this service and understand its permissions.'),
        context: { label: t('o365-setup-context', '{service} · {status}', {
            service: name,
            status: statusCopy(status)
        }) },
        resolve: function () {
            return { allowed: !!document.querySelector('[data-gb-app="o365"]') };
        }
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

window._o365={switchTab:switchTab,navigateFolder:navigateFolder,navigateTo:navigateTo,downloadFile:downloadFile,showCreateMeeting:showCreateMeeting,createMeeting:createMeeting,syncNow:syncNow,updateSync:updateSync,connectAccount:connectAccount,disconnectAccount:disconnectAccount,showModal:showModal,hideModal:hideModal,loadAll:loadAll};
init();
})();

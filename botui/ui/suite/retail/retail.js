(function(){
if (window.GBAppLifecycle) GBAppLifecycle.begin("retail");
var state={branches:[],stock:[],promos:[],suppliers:[],topProducts:[],currentTab:'dashboard',currentBranch:'all',currentPeriod:'today',editingBranchId:null,editingPromoId:null,branchDenied:false,stockDenied:false,promosDenied:false,branchesError:false,stockError:false,promosError:false,suppliersError:false,topProductsError:false,ordersCount:null,ordersLoaded:false,ordersError:false,stockTicket:0,branchesTicket:0,promosTicket:0,topProductsTicket:0,ordersTicket:0,alertReturnSearch:'',branchesLoaded:false,stockLoaded:false,promosLoaded:false,topProductsLoaded:false};

var kit = window.GBAppKit;
function escapeHtml(value){ return kit.escapeHtml(value); }
function retailInterpolate(text,params){
    if(!params) return text;
    return Object.keys(params).reduce(function(value,name){
        var escaped=name.replace(/[.*+?^${}()|[\]\\]/g,"\\$&");
        return value.replace(new RegExp("\\{\\s*\\$?"+escaped+"\\s*\\}","g"),String(params[name]));
    },text);
}
function label(key,fallback,params){
    var text=window.gbT?window.gbT(key,fallback,params):fallback;
    if(text==null) text=fallback;
    return retailInterpolate(String(text),params);
}
function metricMoney(value){ return window.GBRetailMetrics?window.GBRetailMetrics.money(value):'—'; }
function metricFinite(value){ return window.GBRetailMetrics?window.GBRetailMetrics.finite(value):null; }
function showFeedback(msg,type){ return kit.showFeedback('retail', msg, type); }
async function apiCall(url,options){
    if(kit && typeof kit.apiCallDetailed==='function') return kit.apiCallDetailed('retail', url, options);
    try{ var data=await kit.apiCall('retail', url, options); return {ok:data!==null,status:data!==null?200:0,data:data}; }
    catch(e){ return {ok:false,status:e.status||0,error:e.message,data:null}; }
}
var states=window.GBRetailStates||{loading:function(){},empty:function(){},filtered:function(){},error:function(){},denied:function(){}};

function switchTab(tab,btn){
    state.currentTab=tab;
    kit.switchTab(tab,btn,{tabSelector:'.retail-tabs [role="tab"], .retail-tabs .retail-tab',panelSelector:'.retail-panel'});
    if(window.GBRetailLayout) window.GBRetailLayout.revealTab(btn);
}

function branchValue(b){ return b ? String(b.id==null?(b.code||''):b.id) : ''; }
function branchMatches(b,value){ return !!b && value!=null && value!=='' && value!=='all' && (String(b.id)===String(value) || String(b.code)===String(value)); }
function branchKeys(value){
    if(!value || value==='all') return null;
    var b=(state.branches||[]).filter(function(x){return branchMatches(x,value)})[0];
    return [value,b&&b.id,b&&b.code,b&&b.name].filter(function(k){return k!=null&&k!==''}).map(String);
}
function inBranch(s){
    var keys=branchKeys(state.currentBranch);
    return !keys || [s.branch_id,s.branch_code,s.branch,s.branch_name].some(function(k){return k!=null&&k!==''&&keys.indexOf(String(k))!==-1});
}
function stockSku(s){ return String(s.sku||s.product_id||s.id||''); }
function stockBranch(s){ return String(s.branch_id||s.branch_code||s.branch||''); }
function getFilteredStock(){ return (state.stock||[]).filter(inBranch); }
function getFilteredBranches(){ var keys=branchKeys(state.currentBranch); return (state.branches||[]).filter(function(b){return !keys||keys.indexOf(String(b.id))!==-1||keys.indexOf(String(b.code))!==-1;}); }

function scopeQuery(){
    var q=[],keys=branchKeys(state.currentBranch);
    if(keys) q.push('branch_id='+encodeURIComponent(keys[1]||keys[0]));
    q.push('period='+encodeURIComponent(state.currentPeriod));
    return '?'+q.join('&');
}

function filterBranch(branchId){
    state.currentBranch=branchId;state.stockTicket+=1;state.ordersTicket+=1;
    loadStock();
    loadTopProducts();
    loadOrders();
    loadPromos();
    updateStats();
    renderDashboard();
    renderPricing();
    var note=document.getElementById('retail-stock-scope');
    if(note) note.textContent=branchLabel(branchId)+' · '+periodLabel(state.currentPeriod);
}

function branchLabel(id){
    if(!id || id==='all') return window.gbT?window.gbT('retail-all-branches','All branches'):'All branches';
    var match=(state.branches||[]).filter(function(b){return branchMatches(b,id)})[0];
    return match?(match.name||match.code||String(id)):String(id);
}

function periodLabel(value){
    var key=value==='30d'?'retail-period-30d':value==='7d'?'retail-period-7d':'retail-period-today',fallback=value==='30d'?'Last 30 days':value==='7d'?'Last 7 days':'Today';
    return window.gbT?window.gbT(key,fallback):fallback;
}

function populateBranchFilter(){
    var select=document.getElementById('retail-branch-filter');
    if(!select) return;
    if(state.branchDenied){
        select.innerHTML='<option value="" selected>'+escapeHtml(label('retail-branches-denied','Branch access was denied. The filter stays empty instead of showing every branch.'))+'</option>';
        select.disabled=true;
        return;
    }
    var allLabel=window.gbT?window.gbT('retail-all-branches','All branches'):'All branches';
    var options=['<option value="all"'+(state.currentBranch==='all'?' selected':'')+'>'+escapeHtml(allLabel)+'</option>'];
    (state.branches||[]).forEach(function(b){
        var value=branchValue(b);
        if(!value) return;
        options.push('<option value="'+escapeHtml(value)+'"'+(branchMatches(b,state.currentBranch)?' selected':'')+'>'+escapeHtml(b.name||b.code||value)+'</option>');
    });
    if(!state.branches.length) options=['<option value="" selected>'+escapeHtml(label('retail-branches-empty','No authorized branches'))+'</option>'];
    select.innerHTML=options.join('');
    select.disabled=!state.branches.length;
    if(!state.branches.length) state.currentBranch='';
    else if(state.currentBranch!=='all' && !state.branches.some(function(b){return branchMatches(b,state.currentBranch)})) state.currentBranch='all';
}

function updateStats(){
    var metrics = window.GBRetailMetrics;
    var values = metrics
        ? metrics.statValues({stock:getFilteredStock(),stockLoaded:state.stockLoaded,topProducts:state.topProducts,topProductsLoaded:state.topProductsLoaded,ordersCount:state.ordersCount,ordersLoaded:state.ordersLoaded,promos:state.promos,promosLoaded:state.promosLoaded,currentBranch:state.currentBranch})
        : {'stat-revenue':'—','stat-orders':'—','stat-low-stock':'—','stat-promos':'—'};
    if (window.GBAppKit && window.GBAppKit.setStatValues) return window.GBAppKit.setStatValues(values);
    Object.keys(values).forEach(function(id){ var el=document.getElementById(id); if(el) el.textContent=String(values[id]); });
}

function renderDashboard(){
    if(!window.GBRetailDashboard) return;
    return window.GBRetailDashboard.render({
        state:state, states:states, esc:escapeHtml, money:metricMoney, finite:metricFinite,
        label:label, stockSku:stockSku, stockBranch:stockBranch, branches:getFilteredBranches(), stock:getFilteredStock(),
        reload:{branches:loadBranches,stock:loadStock,topProducts:loadTopProducts}
    });
}

function renderBranches(){
    var tbody=document.getElementById('branches-tbody');
    if(!tbody)return;
    if(state.branches.length===0){
        if(state.branchDenied) states.denied(tbody,loadBranches,'table');
        else if(state.branchesError) states.error(tbody,loadBranches,'table');
        else states.empty(tbody,{titleKey:'retail-branches-empty',titleFallback:'No authorized branches'});
        return;
    }
    tbody.innerHTML=state.branches.map(function(b){
        var status = (b.status==='active')?'active':'inactive';
        return '<tr>'
            +'<td>'+escapeHtml(b.code||'')+'</td>'
            +'<td>'+escapeHtml(b.name||'')+'</td>'
            +'<td>'+escapeHtml(b.address||'')+'</td>'
            +'<td>'+escapeHtml(b.manager||'')+'</td>'
            +'<td>'+escapeHtml(metricMoney(b.stock_value))+'</td>'
            +'<td><span class="retail-badge '+status+'">'+escapeHtml(status)+'</span></td>'
            +'<td><button class="retail-btn" type="button" data-retail-edit-branch="'+escapeHtml(String(b.id==null?'':b.id))+'">Edit</button></td>'
            +'</tr>';
    }).join('');
    tbody.querySelectorAll('[data-retail-edit-branch]').forEach(function(btn){
        btn.addEventListener('click', function(){ editBranch(this.getAttribute('data-retail-edit-branch')); });
    });
}

function renderStock(){
    var tbody=document.getElementById('stock-tbody');
    if(!tbody)return;
    var filtered=getFilteredStock();
    if(filtered.length===0){
        document.querySelector('#retail-stock-results p').hidden = true;
        if(state.branchDenied || state.stockDenied) states.denied(tbody,loadStock,'table');
        else if(state.stockError) states.error(tbody,loadStock,'table');
        else if(state.currentBranch && state.currentBranch!=='all') states.filtered(tbody,{onAction:function(){filterBranch('all');}});
        else states.empty(tbody,{titleKey:'retail-no-stock',titleFallback:'No stock entries for this branch and period.'});
        return;
    }
    tbody.innerHTML=filtered.map(function(s){
        var avail = metricFinite(s.available), min = metricFinite(s.min);
        var availability = String(s.availability||'').toLowerCase();
        var unlimited = availability==='unlimited' || (avail!==null && avail<0);
        var unavailable = availability==='unavailable' || (!unlimited && avail===null);
        var status=unlimited?'unlimited':unavailable?'unknown':avail<=0?'out':(min!==null&&avail<=min)?'low':'in';
        var statusText=status==='unlimited'?label('retail-stock-unlimited','Unlimited'):status;
        var quantity=function(value){ return unlimited?label('retail-stock-unlimited','Unlimited'):String(value==null?'':value); };
        var subject = s.product_id || s.sku || s.id || '';
        return '<tr data-retail-sku="'+escapeHtml(String(s.sku||''))+'" data-retail-key="'+escapeHtml(stockSku(s))+'" data-retail-product="'+escapeHtml(String(s.product||''))+'" data-retail-branch="'+escapeHtml(stockBranch(s))+'">'
            +'<td>'+escapeHtml(s.sku||'')+'</td>'
            +'<td>'+escapeHtml(s.product||'')+'</td>'
            +'<td>'+escapeHtml(s.branch_name||'')+'</td>'
            +'<td>'+escapeHtml(quantity(s.on_hand))+'</td>'
            +'<td>'+escapeHtml(String(s.reserved==null?'':s.reserved))+'</td>'
            +'<td>'+escapeHtml(quantity(s.available))+'</td>'
            +'<td>'+escapeHtml(String(s.min==null?'':s.min))+'</td>'
            +'<td><span class="retail-badge '+escapeHtml(status)+'">'+escapeHtml(statusText)+'</span></td>'
            +'<td><button class="retail-btn" type="button" data-retail-goal="'+escapeHtml(String(subject))+'">'+escapeHtml(goalLabel())+'</button></td>'
            +'</tr>';
    }).join('');
    searchStock(document.getElementById('stock-search').value);
}

function goalLabel(){ return (window.gbT ? window.gbT('goals-link-add','Link to objective') : 'Link to objective'); }

function openGoalPicker(id){
    var panel=document.getElementById('retail-goal-panel');
    if(!panel || !id) return;
    if(!window.GBGoalPicker || typeof window.GBGoalPicker.mount!=='function') return;
    panel.hidden=false;
    window.GBGoalPicker.mount(panel, 'product:'+id);
    if(typeof panel.scrollIntoView==='function') panel.scrollIntoView({block:'nearest'});
}

function renderPromos(){
    var tbody=document.getElementById('promos-tbody');
    if(!tbody)return;
    if(state.promos.length===0){
        if(state.promosDenied || state.promosError) states.error(tbody,loadPromos,'table');
        else states.empty(tbody,{titleKey:'retail-no-promotions',titleFallback:'No active promotions'});
        return;
    }
    tbody.innerHTML=state.promos.map(function(p){
        var status = (p.status==='active')?'active':'inactive';
        return '<tr>'
            +'<td>'+escapeHtml(p.name||'')+'</td>'
            +'<td>'+escapeHtml(p.type||'')+'</td>'
            +'<td>'+escapeHtml(String(p.discount==null?'':p.discount))+'</td>'
            +'<td>'+escapeHtml(String(p.valid_from==null?'':p.valid_from))+'</td>'
            +'<td>'+escapeHtml(String(p.valid_to==null?'':p.valid_to))+'</td>'
            +'<td><span class="retail-badge '+status+'">'+escapeHtml(status)+'</span></td>'
            +'</tr>';
    }).join('');
}

function renderSuppliers(){
    var tbody=document.getElementById('suppliers-tbody');
    if(!tbody)return;
    if(state.suppliers.length===0){
        if(state.suppliersError) states.error(tbody,loadSuppliers,'table');
        else states.empty(tbody,{titleKey:'retail-no-suppliers',titleFallback:'No suppliers'});
        return;
    }
    tbody.innerHTML=state.suppliers.map(function(s){
        var rating = Math.max(0, Math.min(5, Math.round(Number(s.rating||0))));
        var stars='★'.repeat(rating)+'☆'.repeat(5-rating);
        return '<tr>'
            +'<td>'+escapeHtml(s.cnpj||'')+'</td>'
            +'<td>'+escapeHtml(s.name||'')+'</td>'
            +'<td>'+escapeHtml(s.contact||'')+'</td>'
            +'<td>'+escapeHtml(s.email||'')+'</td>'
            +'<td>'+escapeHtml(String(s.lead_time_days==null?'':s.lead_time_days))+' days</td>'
            +'<td><span style="color:var(--id-warn-text)">'+escapeHtml(stars)+'</span></td>'
            +'</tr>';
    }).join('');
}

function renderPricing(){
    var grid=document.getElementById('pricing-grid');
    if(!grid)return;
    var source=(!state.currentBranch || state.currentBranch === 'all') ? state.branches
        : state.branches.filter(function(b){return String(b.id)===String(state.currentBranch) || String(b.code)===String(state.currentBranch)});
    var rules=source.flatMap(function(b){return b.pricing_rules||[]});
    if(rules.length===0){states.empty(grid,{icon:'dollar',titleKey:'retail-no-pricing-rules',titleFallback:'No Pricing Rules',descKey:'retail-no-pricing-rules-desc',descFallback:'Configure price tiers and branch-specific pricing'});return}
    grid.innerHTML=rules.map(function(r){
        return '<div class="retail-card"><h4>'+escapeHtml(r.name||'')+'</h4><div class="retail-list-row"><span>Margin</span><span>'+escapeHtml(String(r.margin==null?'':r.margin))+'%</span></div><div class="retail-list-row"><span>Min Margin</span><span>'+escapeHtml(String(r.min_margin==null?'':r.min_margin))+'%</span></div><div class="retail-list-row"><span>Markup</span><span>'+escapeHtml(String(r.markup==null?'':r.markup))+'×</span></div></div>';
    }).join('');
}

async function loadBranches(){
    var ticket=++state.branchesTicket;
    states.loading(document.getElementById('branches-tbody'),'table');
    var result=await apiCall('/api/retail/branches'+scopeQuery());
    if(ticket!==state.branchesTicket) return;
    if(!result.ok){
        state.branches=[];state.branchesLoaded=false;
        state.branchDenied=result.status===401||result.status===403;state.branchesError=!state.branchDenied;
        populateBranchFilter();renderBranches();renderDashboard();updateStats();
        var note=document.getElementById('retail-stock-scope');
        if(note) note.textContent=state.branchDenied
            ? label('retail-branches-denied','Branch access was denied. The filter stays empty instead of showing every branch.')
            : label('retail-branches-unavailable','Branches are unavailable right now. No branch options are shown.');
        return;
    }
    var data=result.data;
    var list=data?(Array.isArray(data)?data:(data.items||[])):[];
    state.branches=list.filter(function(b){return b&&(b.id||b.code)});
    state.branchesLoaded=true;state.branchDenied=false;state.branchesError=false;
    populateBranchFilter();renderBranches();renderDashboard();renderPricing();updateStats();
}

async function loadStock(){
    var ticket=++state.stockTicket;
    document.querySelector('#retail-stock-results p').hidden = true;
    states.loading(document.getElementById('stock-tbody'),'table');
    var result=await apiCall('/api/retail/stock'+scopeQuery());
    if(ticket!==state.stockTicket) return;
    state.stockDenied=!result.ok && (result.status===401||result.status===403);state.stockError=!result.ok && !state.stockDenied;
    if(result.ok){
        var data=result.data;
        state.stock=Array.isArray(data)?data:(data.items||[]);state.stockLoaded=true;
        state.stockDenied=false;state.stockError=false;
        renderStock();updateStats();renderDashboard();
    }else{
        state.stock=[];state.stockLoaded=false;renderStock();updateStats();renderDashboard();
    }
}

async function loadPromos(){
    var ticket=++state.promosTicket;
    states.loading(document.getElementById('promos-tbody'),'table');
    var result=await apiCall('/api/retail/promotions'+scopeQuery());
    if(ticket!==state.promosTicket) return;
    state.promosDenied=!result.ok && (result.status===401||result.status===403);state.promosError=!result.ok && !state.promosDenied;
    if(result.ok){
        var data=result.data;
        state.promos=Array.isArray(data)?data:(data.items||[]);state.promosLoaded=true;
        state.promosDenied=false;state.promosError=false;
        renderPromos();updateStats();
    }else{state.promos=[];state.promosLoaded=false;renderPromos();updateStats();}
}

async function loadSuppliers(){
    states.loading(document.getElementById('suppliers-tbody'),'table');
    var result=await apiCall('/api/retail/suppliers');
    state.suppliersError=!result.ok;
    if(result.ok){var data=result.data;state.suppliers=Array.isArray(data)?data:[];state.suppliersError=false;renderSuppliers()}
    else{state.suppliers=[];renderSuppliers()}
}

async function loadOrders(){
    var ticket=++state.ordersTicket;
    var result=await apiCall('/api/retail/orders-summary'+scopeQuery());
    if(ticket!==state.ordersTicket) return;
    state.ordersError=!result.ok;
    if(result.ok){
        var data=result.data;
        var value=metricFinite(data&&data.orders);
        state.ordersCount=value;state.ordersLoaded=value!==null;state.ordersError=false;
    }else{state.ordersCount=null;state.ordersLoaded=false;}
    updateStats();
}

async function loadTopProducts(){
    var ticket=++state.topProductsTicket;
    states.loading(document.getElementById('top-products-list'),'list');
    var result=await apiCall('/api/retail/top-products'+scopeQuery());
    if(ticket!==state.topProductsTicket) return;
    state.topProductsError=!result.ok;
    if(result.ok){
        var data=result.data;
        state.topProducts=Array.isArray(data)?data:(data.items||[]);state.topProductsLoaded=true;
        state.topProductsError=false;
        renderDashboard();updateStats();
    }else{state.topProducts=[];state.topProductsLoaded=false;renderDashboard();updateStats();}
}

function drillIntoStock(sku,branch){
    if(window.GBRetailWorkflow) window.GBRetailWorkflow.drill(sku,branch);
}

function backToAlerts(){
    if(window.GBRetailWorkflow) window.GBRetailWorkflow.back();
}

function askChat(){
    if(window.GBRetailChat && typeof window.GBRetailChat.open==='function') window.GBRetailChat.open();
}

function searchStock(q){
    const term = String(q || '').trim().toLowerCase();
    const rows = document.querySelectorAll('#stock-tbody tr[data-retail-key]');
    let found = false;
    rows.forEach(row => {
        const text = [row.textContent, row.dataset.retailKey, row.dataset.retailSku, row.dataset.retailProduct].join(' ');
        row.hidden = !text.toLowerCase().includes(term);
        if (!row.hidden) found = true;
    });
    document.querySelector('#retail-stock-results p').hidden = !rows.length || found;
}

async function apiPost(url, body){ return apiCall(url,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)}); }

function openModal(id){
    const modal = document.getElementById(id);
    const root = modal?.closest('.retail-container');
    if (!root || root.querySelector('.retail-content').inert) return;
    if (window.GBRetailLayout) window.GBRetailLayout.beforeModal();
    kit.showModal(modal);
    root.querySelector('.retail-content').inert = true;
    modal.querySelector('.retail-modal-dialog').scrollTop = 0;
    modal.querySelector('h2').focus({ preventScroll: true });
}

function closeModal(id){
    const modal = document.getElementById(id);
    const root = modal?.closest('.retail-container');
    if (!root || modal.style.display === 'none') return;
    kit.hideModal(modal);
    root.querySelector('.retail-content').inert = false;
    if (window.GBRetailLayout) window.GBRetailLayout.afterModal();
}

function openNewRecord(id){
    const form = document.querySelector('#' + id + ' form');
    if (!form) return;
    form.reset();
    openModal(id);
}

function showCreateBranch(){state.editingBranchId=null;openNewRecord('retailBranchModal');}
function showCreatePromo(){state.editingPromoId=null;openNewRecord('retailPromoModal');}
function showCreateSupplier(){openNewRecord('retailSupplierModal');}

async function editBranch(id){
    var result=await apiCall('/api/retail/branches');
    var data=result.ok?result.data:null;
    var list=Array.isArray(data)?data:(data&&data.items)||[];
    var b=list.find(function(x){return String(x.id)===String(id);});
    if(!b){showFeedback(result.ok?'Branch not found':'Branch unavailable','error');return;}
    state.editingBranchId=id;
    var set=function(i,v){var e=document.getElementById(i);if(e)e.value=v == null ? '' : v;};
    set('branchCode',b.code);set('branchName',b.name);set('branchAddress',b.address);set('branchManager',b.manager);
    set('branchStock',b.stock_value);set('branchStatus',b.status);
    openModal('retailBranchModal');
}

async function submitBranch(e){
    if(e)e.preventDefault();
    var name=document.getElementById('branchName').value.trim();
    if(!name){showFeedback('Name is required','error');return;}
    var payload={code:document.getElementById('branchCode').value.trim(),name:name,address:document.getElementById('branchAddress').value.trim(),manager:document.getElementById('branchManager').value.trim(),status:document.getElementById('branchStatus').value,stock_value:document.getElementById('branchStock').value};
    var url=state.editingBranchId?('/api/retail/branches/'+state.editingBranchId):'/api/retail/branches';
    var method=state.editingBranchId?'PUT':'POST';
    var result = await apiCall(url, {method:method, headers:{'Content-Type':'application/json'}, body:JSON.stringify(payload)});
    if(!result.ok) return;
    closeModal('retailBranchModal');showFeedback('Branch saved','success');loadBranches();
}

async function submitPromo(e){
    if(e)e.preventDefault();
    var name=document.getElementById('promoName').value.trim();
    if(!name){showFeedback('Name is required','error');return;}
    var payload={name:name,type:document.getElementById('promoType').value,discount:document.getElementById('promoDiscount').value,valid_from:document.getElementById('promoFrom').value||null,valid_to:document.getElementById('promoTo').value||null,status:document.getElementById('promoStatus').value};
    var res=await apiPost('/api/retail/promotions',payload);
    if(res.ok){closeModal('retailPromoModal');showFeedback('Promotion created','success');loadPromos();}
}

async function submitSupplier(e){
    if(e)e.preventDefault();
    var name=document.getElementById('supplierName').value.trim();
    if(!name){showFeedback('Name is required','error');return;}
    var payload={cnpj:document.getElementById('supplierCnpj').value.trim(),name:name,contact:document.getElementById('supplierContact').value.trim(),email:document.getElementById('supplierEmail').value.trim(),lead_time_days:parseInt(document.getElementById('supplierLead').value||'0',10),rating:parseFloat(document.getElementById('supplierRating').value||'0')};
    var res=await apiPost('/api/retail/suppliers',payload);
    if(res.ok){closeModal('retailSupplierModal');showFeedback('Supplier created','success');loadSuppliers();}
}

function filterPeriod(value){
    state.currentPeriod = value || 'today';
    filterBranch(state.currentBranch);
}

function loadAll(){loadBranches();loadStock();loadPromos();loadSuppliers();loadTopProducts();loadOrders();renderPricing()}

function init(){
    var root = document.querySelector('[data-gb-app="retail"]');
    if (!root) return;
    window.GBRetailEvents.bind(root, window._retail);
    var tabs = Array.prototype.slice.call(root.querySelectorAll('.retail-tabs [data-tab]'));
    var active = tabs.filter(function(t){ return t.classList.contains('active') || t.getAttribute('aria-selected') === 'true'; })[0] || tabs[0];
    if (active) switchTab(active.getAttribute('data-tab') || 'dashboard', active);
    loadAll();
}

window._retail={state:state,askChat:askChat,openGoalPicker:openGoalPicker,filterPeriod:filterPeriod,switchTab:switchTab,filterBranch:filterBranch,loadBranches:loadBranches,loadStock:loadStock,loadPromos:loadPromos,loadSuppliers:loadSuppliers,loadTopProducts:loadTopProducts,loadOrders:loadOrders,searchStock:searchStock,updateStats:updateStats,renderDashboard:renderDashboard,renderBranches:renderBranches,renderStock:renderStock,renderPromos:renderPromos,renderSuppliers:renderSuppliers,renderPricing:renderPricing,drillIntoStock:drillIntoStock,backToAlerts:backToAlerts,branchKeys:branchKeys,showCreateBranch:showCreateBranch,showCreatePromo:showCreatePromo,showCreateSupplier:showCreateSupplier,editBranch:editBranch,loadAll:loadAll,submitBranch:submitBranch,submitPromo:submitPromo,submitSupplier:submitSupplier,openModal:openModal,closeModal:closeModal};
init();
})();

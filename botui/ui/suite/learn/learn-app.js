"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("learn");
(function(){
var courses=[];
var certifications=[];
var progress={};
var currentTab='courses';
var selectedCourse=null;
var enrolling=false;

function t(key,fallback,params){
    if(typeof window.gbT!=='function')return fallback;
    var value=window.gbT(key,fallback,params||{});
    if(value==null)return fallback;
    var text=String(value);
    Object.keys(params||{}).forEach(function(name){text=text.split('{'+name+'}').join(String(params[name]));});
    return text;
}

function progressOf(course){
    var value=course&&course.progress!=null?Number(course.progress):0;
    return isFinite(value)?Math.max(0,Math.min(100,value)):0;
}

function isEnrolled(course){
    return Boolean(course&&(course.enrolled===true||course.enrollment_id||progressOf(course)>0));
}

function isCompleted(course){
    return Boolean(course&&(course.completed===true||progressOf(course)>=100));
}
var draftState=null;
var draftSnapshot=null;
var draftOrigin=null;
var contentRequestInFlight=false;
var aiRequestInFlight=false;
var aiRequestToken=0;
var lastApiStatus=0;

function tr(key,fallback,params){
    if(typeof window.gbT==='function')return window.gbT(key,fallback,params);
    if(!params)return fallback;
    return fallback.replace(/\{\s*\$?([^{}]+?)\s*\}/g,function(token,name){
        return Object.prototype.hasOwnProperty.call(params,name)?String(params[name]):token;
    });
}

function showFeedback(msg,type){
    var el=document.getElementById('la-feedback');
    if(!el){
        el=document.createElement('div');
        el.id='la-feedback';
        el.style.cssText='position:fixed;top:16px;right:16px;padding:10px 16px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);transition:opacity .3s';
        el.setAttribute('aria-atomic','true');
        document.body.appendChild(el);
    }
    var isError=type==='error';
    el.setAttribute('role',isError?'alert':'status');
    el.setAttribute('aria-live',isError?'assertive':'polite');
    el.textContent=msg;
    el.style.background=isError?'var(--id-danger-icon)':'var(--id-success)';
    el.style.color='#fff';
    el.style.opacity='1';
    setTimeout(function(){el.style.opacity='0'},3000);
}

function apiErrorMessage(status){
    if(status===401)return tr('learn-app-error-signin','Sign in to create or save learning content.');
    if(status===403)return tr('learn-app-error-restricted','You do not have permission to author learning content. Ask an administrator for access.');
    return tr('learn-app-error-request','The request could not be completed. Please try again.');
}

async function apiCall(url,options){
    lastApiStatus=0;
    try{
        var request=(window.GBSession&&typeof window.GBSession.fetch==='function')
            ? window.GBSession.fetch(url,options)
            : fetch(url,options);
        var r=await request;
        if(!r.ok){
            lastApiStatus=r.status;
            throw new Error('HTTP '+r.status);
        }
        var t=await r.text();
        return t?JSON.parse(t):null;
    }catch(e){
        showFeedback(apiErrorMessage(lastApiStatus),'error');
        return null;
    }
}

function setCreatorStatus(msg,isError){
    var el=document.getElementById('la-creator-status');
    if(!el)return;
    el.textContent=msg;
    el.setAttribute('role',isError?'alert':'status');
    el.setAttribute('aria-live',isError?'assertive':'polite');
    if(isError)el.setAttribute('data-tone','error');
    else el.removeAttribute('data-tone');
}

function authoringRestriction(){
    var auth=(window.GBSession&&window.GBSession.auth)||window.__GB_SESSION__||null;
    if(!auth)return '';
    var role=String(auth.role||'').toLowerCase();
    if(role==='guest'||role==='anonymous'||role==='viewer'||role==='read-only'||role==='readonly'){
        return tr('learn-app-error-restricted','You do not have permission to author learning content. Ask an administrator for access.');
    }
    if(auth.is_authenticated===false||auth.authenticated===false||auth.status==='anonymous'){
        return tr('learn-app-error-signin','Sign in to create or save learning content.');
    }
    return '';
}

function readEditor(){
    var title=document.getElementById('la-content-title');
    var desc=document.getElementById('la-content-desc');
    var type=document.getElementById('la-content-type');
    return {title:title?title.value:'',description:desc?desc.value:'',type:type?type.value:'lesson'};
}

function writeEditor(snapshot){
    if(!snapshot)return;
    var title=document.getElementById('la-content-title');
    var desc=document.getElementById('la-content-desc');
    var type=document.getElementById('la-content-type');
    if(title)title.value=snapshot.title||'';
    if(desc)desc.value=snapshot.description||'';
    if(type)type.value=snapshot.type||'lesson';
}

function templateLabel(type){
    if(type==='quiz')return tr('learn-app-quiz','Quiz');
    if(type==='video')return tr('nav-video','Video');
    if(type==='document')return tr('learn-app-document','Document');
    if(type==='interactive')return tr('learn-app-interactive','Interactive');
    if(type==='assistant')return tr('learn-app-ai-assist','AI Assist');
    return tr('learn-app-lesson','Lesson');
}

function setTemplateSelection(type){
    document.querySelectorAll('.learn-app-template-card').forEach(function(card){
        card.setAttribute('aria-pressed',card.getAttribute('data-template')===type?'true':'false');
    });
}

function focusEditorTitle(){
    var title=document.getElementById('la-content-title');
    if(title&&typeof title.focus==='function')title.focus();
}

function updateAiControls(){
    var assistant=!!(draftState&&draftState.assistant);
    var aiBtn=document.getElementById('la-ai-draft');
    var review=document.getElementById('la-ai-review');
    if(aiBtn)aiBtn.hidden=!assistant;
    if(review&&!assistant)review.hidden=true;
}

function setEditorBusy(busy){
    ['la-save-draft','la-publish-content','la-cancel-draft','la-ai-draft','la-ai-apply'].forEach(function(id){
        var el=document.getElementById(id);
        if(el)el.disabled=!!busy;
    });
}

function switchTab(tab,btn){
    currentTab=tab;
    document.querySelectorAll('.learn-app-tab').forEach(function(t){t.classList.remove('active')});
    document.querySelectorAll('.learn-app-panel').forEach(function(p){p.classList.remove('active')});
    if(btn)btn.classList.add('active');
    var panel=document.getElementById('la-panel-'+tab);
    if(panel)panel.classList.add('active');
}

function updateStats(){
    var el1=document.getElementById('la-stat-hours');
    var el2=document.getElementById('la-stat-completed');
    var el3=document.getElementById('la-stat-streak');
    var el4=document.getElementById('la-stat-badges');
    if(el1)el1.textContent=(progress.hours_learned||0).toFixed(1);
    if(el2)el2.textContent=progress.courses_completed||0;
    if(el3)el3.textContent=(progress.streak||0)+' days';
    if(el4)el4.textContent=(progress.badges||[]).length;
}

function learnIcon(value, fallback, size){
    var name=(value && window.GBIcons && window.GBIcons.names.indexOf(value)>=0)?value:fallback;
    return window.GBIcons?window.GBIcons.html(name,size||16):'';
}

function renderCourses(){
    var grid=document.getElementById('la-courses-grid');
    if(!grid)return;
    if(courses.length===0){grid.innerHTML='<div class="learn-app-empty" role="status" aria-live="polite"><div class="learn-app-empty-icon" aria-hidden="true">'+learnIcon(null,'book',34)+'</div><h3>No Courses Available</h3><p>Check back later for new content</p></div>';return}
    grid.innerHTML=courses.map(function(c){
        var diffClass=c.difficulty==='beginner'?'beginner':c.difficulty==='advanced'?'advanced':'intermediate';
        var pct=progressOf(c);
        var enrolled=isEnrolled(c);
        var completed=isCompleted(c);
        var stateBadge=completed
            ? '<span class="learn-app-badge earned">'+t('learn-app-completed','Completed')+'</span>'
            : enrolled
                ? '<span class="learn-app-badge">'+t('learn-app-enrolled','Enrolled')+'</span>'
                : '';
        var action=completed?t('learn-app-review','Review'):enrolled?t('learn-app-continue','Continue'):t('learn-app-start-course','Start Course');
        return '<div class="learn-app-card" onclick="window._learnApp.previewCourse(\''+c.id+'\')">'
            +'<div class="learn-app-card-header"><span class="learn-app-card-icon" aria-hidden="true">'+learnIcon(c.icon,'book',18)+'</span><span class="learn-app-card-title">'+(c.title||'')+'</span><span class="learn-app-badge '+diffClass+'">'+(c.difficulty||'')+'</span>'+stateBadge+'</div>'
            +'<div class="learn-app-card-desc">'+(c.description||'')+'</div>'
            +'<div class="learn-app-card-meta"><span>'+(c.duration||'')+'</span><span>'+(c.lessons||0)+' '+t('learn-app-lessons','lessons')+'</span><span>'+(c.enrolled||0)+' '+t('learn-app-enrolled-count','enrolled')+'</span></div>'
            +(pct>0?'<div class="learn-app-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="'+pct+'"><div class="learn-app-progress-fill" style="width:'+pct+'%"></div></div>':'')
            +'<div class="learn-app-card-actions"><button class="learn-app-btn learn-app-btn-primary" onclick="event.stopPropagation();window._learnApp.previewCourse(\''+c.id+'\')">'+action+'</button></div>'
            +'</div>';
    }).join('');
    renderContinue();
}

function renderContinue(){
    var section=document.getElementById('la-continue');
    if(!section)return;
    var candidates=courses.filter(function(c){return isEnrolled(c)&&!isCompleted(c);});
    candidates.sort(function(a,b){return progressOf(b)-progressOf(a);});
    var course=candidates[0];
    if(!course){
        section.hidden=true;
        return;
    }
    section.hidden=false;
    var title=document.getElementById('la-continue-title');
    var meta=document.getElementById('la-continue-meta');
    var progress=document.getElementById('la-continue-progress');
    var fill=document.getElementById('la-continue-fill');
    var pct=progressOf(course);
    if(title)title.textContent=course.title||'';
    if(meta)meta.textContent=t('learn-app-continue-meta','{pct}% complete · {lessons} lessons · one next action',{pct:Math.round(pct),lessons:course.lessons||0});
    if(progress)progress.hidden=pct<=0;
    if(fill)fill.style.width=pct+'%';
    var run=document.getElementById('la-continue-run');
    if(run){
        run.onclick=function(){previewCourse(course.id)};
    }
}


function renderCertifications(){
    var grid=document.getElementById('la-certs-grid');
    if(!grid)return;
    if(certifications.length===0){grid.innerHTML='<div class="learn-app-empty" role="status" aria-live="polite"><div class="learn-app-empty-icon" aria-hidden="true">'+learnIcon(null,'trophy',34)+'</div><h3>No Certifications</h3><p>Complete courses to earn certifications</p></div>';return}
    grid.innerHTML=certifications.map(function(c){
        var isEarned=c.earned===true;
        return '<div class="learn-app-card">'
            +'<div class="learn-app-card-header"><span class="learn-app-card-icon" aria-hidden="true">'+learnIcon(null,isEarned?'trophy':'clipboard',18)+'</span><span class="learn-app-card-title">'+(c.name||'')+'</span><span class="learn-app-badge '+(isEarned?'earned':'available')+'">'+(isEarned?'Earned':'Available')+'</span></div>'
            +'<div class="learn-app-card-desc">'+(c.description||'')+'</div>'
            +'<div class="learn-app-checklist">'+(c.requirements||[]).map(function(r){return '<div class="learn-app-check '+(r.completed?'done':'pending')+'"><span aria-hidden="true">'+learnIcon(null,r.completed?'checkSquare':'square',15)+'</span><span>'+(r.text||'')+'</span></div>'}).join('')+'</div>'
            +(isEarned?'<div style="margin-top:8px;font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">Earned: '+(c.earned_date||'')+'</div>':'')
            +'</div>';
    }).join('');
}

function renderProgress(){
    var statsList=document.getElementById('la-stats-list');
    if(statsList){
        var stats=[
            {label:'Hours Learned',value:(progress.hours_learned||0).toFixed(1)+'h'},
            {label:'Courses Completed',value:progress.courses_completed||0},
            {label:'Courses In Progress',value:progress.courses_in_progress||0},
            {label:'Current Streak',value:(progress.streak||0)+' days'},
            {label:'Longest Streak',value:(progress.longest_streak||0)+' days'},
            {label:'Avg Session',value:(progress.avg_session||0)+' min'}
        ];
        statsList.innerHTML=stats.map(function(s){
            return '<div style="display:flex;justify-content:space-between;padding:8px 0;border-bottom:1px solid var(--border-color,#334155);font-size: var(--id-text-xs)"><span style="color:var(--text-secondary,var(--id-muted))">'+s.label+'</span><span style="font-weight:600">'+s.value+'</span></div>';
        }).join('');
    }
    var badgesGrid=document.getElementById('la-badges-grid');
    if(badgesGrid){
        var badges=progress.badges||[];
        if(badges.length===0){badgesGrid.innerHTML='<div class="learn-app-empty" role="status" aria-live="polite" style="grid-column:1/-1"><p>No badges earned yet</p></div>';return}
        badgesGrid.innerHTML=badges.map(function(b){
            return '<div class="learn-app-badge-item"><div class="learn-app-badge-icon" aria-hidden="true">'+learnIcon(b.icon,'trophy',20)+'</div><div class="learn-app-badge-name">'+(b.name||'')+'</div><div class="learn-app-badge-date">'+(b.date||'')+'</div></div>';
        }).join('');
    }
}

async function loadCourses(){
    var data=await apiCall('/api/learn/courses');
    if(data){courses=Array.isArray(data)?data:[];renderCourses()}
}

async function loadCertifications(){
    var data=await apiCall('/api/learn/certifications');
    if(data){certifications=Array.isArray(data)?data:[];renderCertifications()}
}

async function loadProgress(){
    var data=await apiCall('/api/learn/progress');
    if(data){progress=data||{};updateStats();renderProgress()}
}

function setPreviewStatus(message,isError){
    var node=document.getElementById('la-preview-status');
    if(!node)return;
    node.textContent=message||'';
    node.classList.toggle('is-error',Boolean(isError));
}

function previewCourse(courseId){
    selectedCourse=courses.find(function(c){return c.id===courseId});
    if(!selectedCourse)return;
    var title=document.getElementById('la-preview-title');
    var body=document.getElementById('la-preview-body');
    if(title)title.textContent=selectedCourse.title||'Course Preview';
    var pct=progressOf(selectedCourse);
    var enrolled=isEnrolled(selectedCourse);
    var completed=isCompleted(selectedCourse);
    if(body){
        body.innerHTML='<div style="margin-bottom:16px"><span class="learn-app-badge '+(selectedCourse.difficulty||'beginner')+'">'+(selectedCourse.difficulty||'beginner')+'</span> <span style="margin-left:8px;font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">'+(selectedCourse.duration||'')+' | '+(selectedCourse.lessons||0)+' '+t('learn-app-lessons','lessons')+'</span></div>'
            +'<p style="font-size: var(--id-text-sm);line-height:1.6;color:var(--text-secondary,var(--id-muted))">'+(selectedCourse.description||'')+'</p>'
            +'<p class="learn-app-preview-state" style="font-size: var(--id-text-xs);font-weight:600">'+(completed?t('learn-app-state-completed','Completed'):enrolled?t('learn-app-state-enrolled','Enrolled'):t('learn-app-state-not-enrolled','Not enrolled'))+(pct>0?' · '+Math.round(pct)+'%':'')+'</p>'
            +'<div class="learn-app-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="'+pct+'"><div class="learn-app-progress-fill" style="width:'+pct+'%"></div></div>'
            +(selectedCourse.features?'<div style="margin-top:16px"><h4 style="font-size: var(--id-text-xs);font-weight:600;margin:0 0 8px 0">Features</h4><div style="display:flex;flex-direction:column;gap:4px">'+(selectedCourse.features||[]).map(function(f){return '<div style="font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">'+learnIcon(null,'check',13)+' '+f+'</div>'}).join('')+'</div></div>':'');
    }
    var enrollBtn=document.getElementById('la-enroll-btn');
    if(enrollBtn){
        enrollBtn.hidden=completed;
        enrollBtn.disabled=enrolled||enrolling;
        enrollBtn.textContent=enrolled?t('learn-app-continue','Continue'):t('learn-app-enroll','Enroll');
        enrollBtn.onclick=function(){if(enrolled){hideModal('la-preview-modal');return;}enrollCourse();};
    }
    setPreviewStatus(enrolled?t('learn-app-enroll-idempotent','You are already enrolled. This lesson keeps your confirmed progress.'):'');
    showModal('la-preview-modal');
}

async function enrollCourse(){
    if(!selectedCourse||enrolling)return;
    if(isEnrolled(selectedCourse)){
        setPreviewStatus(t('learn-app-enroll-idempotent','You are already enrolled.'));
        return;
    }
    var btn=document.getElementById('la-enroll-btn');
    enrolling=true;
    if(btn){btn.disabled=true;btn.textContent=t('learn-app-enrolling','Enrolling…');}
    setPreviewStatus(t('learn-app-enrolling','Enrolling…'));
    var data=await apiCall('/api/learn/courses/'+selectedCourse.id+'/enroll',{method:'POST'});
    enrolling=false;
    if(data){
        selectedCourse.enrolled=true;
        selectedCourse.enrollment_id=data.id||data.enrollment_id||selectedCourse.enrollment_id;
        selectedCourse.progress=Number(data.progress_percent||data.progress||selectedCourse.progress||0);
        setPreviewStatus(t('learn-app-enrolled-ok','Enrolled. Your progress will be saved as you complete lessons.'));
        loadCourses();loadProgress();
        if(btn){btn.disabled=true;btn.textContent=t('learn-app-continue','Continue');}
    }else{
        // Keep the preview open so the learner can retry without losing the
        // completed step; nothing is awarded on a rejected request.
        setPreviewStatus(t('learn-app-enroll-failed','Enrollment was not saved. Check your session and try again.'),true);
        if(btn){btn.disabled=false;btn.textContent=t('learn-app-retry','Retry enrollment');}
    }
}

function createContent(type,trigger){
    var denied=authoringRestriction();
    if(denied){
        setCreatorStatus(denied,true);
        showFeedback(denied,'error');
        if(trigger&&typeof trigger.focus==='function')trigger.focus();
        return;
    }
    if(draftState&&draftState.type===type){
        draftOrigin=trigger||draftOrigin;
        setCreatorStatus(tr('learn-app-draft-already','This draft is already open in the editor.'),false);
        focusEditorTitle();
        return;
    }
    var title=document.getElementById('la-content-title');
    var desc=document.getElementById('la-content-desc');
    var typeEl=document.getElementById('la-content-type');
    if(!draftState){
        draftSnapshot=readEditor();
        if(title)title.value='';
        if(desc)desc.value='';
    }
    draftOrigin=trigger||draftOrigin;
    draftState={type:type,assistant:type==='assistant',savedId:null,savedSignature:null};
    if(typeEl)typeEl.value=(type==='assistant'?'lesson':type);
    var review=document.getElementById('la-ai-review');
    var suggestion=document.getElementById('la-ai-suggestion');
    if(review)review.hidden=true;
    if(suggestion)suggestion.value='';
    setTemplateSelection(type);
    updateAiControls();
    setCreatorStatus(tr('learn-app-draft-open','Draft open: { $type }. Review the text before saving.',{type:templateLabel(type)}),false);
    focusEditorTitle();
}

function cancelDraft(){
    if(!draftState){
        setCreatorStatus(tr('learn-app-draft-choose','Choose a template to start a draft.'),false);
        return;
    }
    var origin=draftOrigin;
    var canceledType=draftState.type;
    aiRequestToken++;
    aiRequestInFlight=false;
    contentRequestInFlight=false;
    writeEditor(draftSnapshot);
    draftSnapshot=null;
    draftState=null;
    setTemplateSelection(null);
    updateAiControls();
    var review=document.getElementById('la-ai-review');
    var suggestion=document.getElementById('la-ai-suggestion');
    if(review)review.hidden=true;
    if(suggestion)suggestion.value='';
    setEditorBusy(false);
    setCreatorStatus(tr('learn-app-draft-canceled','Draft canceled. Your previous editor content was restored.'),false);
    var target=(origin&&origin.isConnected)?origin:document.querySelector('.learn-app-template-card[data-template="'+canceledType+'"]');
    if(target&&typeof target.focus==='function')target.focus();
}

async function requestAiSuggestion(){
    if(aiRequestInFlight)return;
    if(!draftState){
        setCreatorStatus(tr('learn-app-draft-choose','Choose a template to start a draft.'),true);
        return;
    }
    var titleEl=document.getElementById('la-content-title');
    var descEl=document.getElementById('la-content-desc');
    var title=titleEl?titleEl.value:'';
    if(!title){
        setCreatorStatus(tr('learn-app-title-required','Enter a title before saving, publishing or asking AI.'),true);
        if(titleEl)titleEl.focus();
        return;
    }
    var draft=draftState;
    var token=++aiRequestToken;
    aiRequestInFlight=true;
    setEditorBusy(true);
    setCreatorStatus(tr('learn-app-ai-working','Creating an AI suggestion…'),false);
    var data=await apiCall('/api/learn/ai-assist',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({title:title,description:descEl?descEl.value:''})});
    if(token!==aiRequestToken||draftState!==draft){
        aiRequestInFlight=false;
        setEditorBusy(false);
        return;
    }
    aiRequestInFlight=false;
    setEditorBusy(false);
    if(!data||!data.suggestion){
        if(lastApiStatus)setCreatorStatus(apiErrorMessage(lastApiStatus),true);
        return;
    }
    var suggestion=document.getElementById('la-ai-suggestion');
    var review=document.getElementById('la-ai-review');
    if(suggestion)suggestion.value=data.suggestion;
    if(review)review.hidden=false;
    setCreatorStatus(tr('learn-app-ai-review','Review the suggestion, then apply it if it helps.'),false);
    if(suggestion)suggestion.focus();
}

function applyAiSuggestion(){
    var suggestion=document.getElementById('la-ai-suggestion');
    var desc=document.getElementById('la-content-desc');
    if(!draftState||!suggestion||!suggestion.value)return;
    if(desc)desc.value=suggestion.value;
    draftState.savedId=null;
    draftState.savedSignature=null;
    var review=document.getElementById('la-ai-review');
    if(review)review.hidden=true;
    setCreatorStatus(tr('learn-app-ai-applied','Suggestion applied to the draft. Review it before saving.'),false);
    if(desc)desc.focus();
}

async function saveDraft(){
    if(contentRequestInFlight)return;
    if(!draftState){
        setCreatorStatus(tr('learn-app-draft-choose','Choose a template to start a draft.'),true);
        return;
    }
    var titleEl=document.getElementById('la-content-title');
    var descEl=document.getElementById('la-content-desc');
    var typeEl=document.getElementById('la-content-type');
    var title=titleEl?titleEl.value:'';
    var desc=descEl?descEl.value:'';
    var type=typeEl?typeEl.value:'lesson';
    if(!title){
        setCreatorStatus(tr('learn-app-title-required','Enter a title before saving, publishing or asking AI.'),true);
        if(titleEl)titleEl.focus();
        return;
    }
    var signature=JSON.stringify([title,desc,type]);
    if(draftState.savedSignature===signature&&draftState.savedId){
        setCreatorStatus(tr('learn-app-saved-already','This draft was already saved.'),false);
        return;
    }
    var draft=draftState;
    contentRequestInFlight=true;
    setEditorBusy(true);
    var data=await apiCall('/api/learn/content',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({title:title,description:desc,type:type,status:'draft'})});
    contentRequestInFlight=false;
    setEditorBusy(false);
    if(draftState!==draft)return;
    if(data){
        draft.savedId=data.id||true;
        draft.savedSignature=signature;
        setCreatorStatus(tr('learn-app-draft-saved','Draft saved. You can continue editing.'),false);
        showFeedback(tr('learn-app-draft-saved','Draft saved. You can continue editing.'),'success');
    }else if(lastApiStatus){
        setCreatorStatus(apiErrorMessage(lastApiStatus),true);
    }
}

async function publishContent(){
    if(contentRequestInFlight)return;
    var titleEl=document.getElementById('la-content-title');
    var descEl=document.getElementById('la-content-desc');
    var typeEl=document.getElementById('la-content-type');
    var title=titleEl?titleEl.value:'';
    if(!title){
        setCreatorStatus(tr('learn-app-title-required','Enter a title before saving, publishing or asking AI.'),true);
        if(titleEl)titleEl.focus();
        return;
    }
    var desc=descEl?descEl.value:'';
    var type=typeEl?typeEl.value:'lesson';
    var draft=draftState;
    contentRequestInFlight=true;
    setEditorBusy(true);
    var data=await apiCall('/api/learn/content',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({title:title,description:desc,type:type,status:'published'})});
    contentRequestInFlight=false;
    setEditorBusy(false);
    if(draftState!==draft)return;
    if(data){
        setCreatorStatus(tr('learn-app-published','Content published.'),false);
        showFeedback(tr('learn-app-published','Content published.'),'success');
    }else if(lastApiStatus){
        setCreatorStatus(apiErrorMessage(lastApiStatus),true);
    }
}

function explainLesson(){
    if(!selectedCourse)return;
    if(!window.GBEntityChat||typeof window.GBEntityChat.open!=='function'){
        setPreviewStatus(t('learn-app-chat-unavailable','Chat is not available here. Open Chat from the desktop to explain a lesson section.'),true);
        return;
    }
    // One permitted learning resource and a section reference only: no
    // assessment answers, scores or learner records leave Learn.
    window.GBEntityChat.open({
        app:'learn',
        title:t('learn-app-explain-section','Explain this section'),
        question:t('learn-app-explain-question','Can you explain the main idea of this section?'),
        context:{label:t('learn-app-explain-context','Lesson: {course} · overview',{course:selectedCourse.title||''})},
        resolve:function(){return {allowed:Boolean(selectedCourse&&document.getElementById('la-preview-modal').style.display!=='none')};}
    });
}

function showModal(id){var el=document.getElementById(id);if(el)el.style.display='flex'}

function hideModal(id){var el=document.getElementById(id);if(el)el.style.display='none'}

function loadAll(){loadCourses();loadCertifications();loadProgress()}

window._learnApp={switchTab:switchTab,previewCourse:previewCourse,enrollCourse:enrollCourse,explainLesson:explainLesson,createContent:createContent,cancelDraft:cancelDraft,requestAiSuggestion:requestAiSuggestion,applyAiSuggestion:applyAiSuggestion,saveDraft:saveDraft,publishContent:publishContent,showModal:showModal,hideModal:hideModal,loadCourses:loadCourses,loadCertifications:loadCertifications,loadProgress:loadProgress,loadAll:loadAll};
loadAll();
})();

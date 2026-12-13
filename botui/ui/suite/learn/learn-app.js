"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("learn");
(function(){
var courses=[];
var certifications=[];
var progress={};
var currentTab='courses';
var selectedCourse=null;

function t(key,fallback,params){
    if(typeof window.gbT!=='function')return fallback;
    var value=window.gbT(key,fallback,params||{});
    if(value==null)return fallback;
    var text=String(value);
    Object.keys(params||{}).forEach(function(name){text=text.split('{'+name+'}').join(String(params[name]));});
    return text;
}

var _learnEnroll = window.GBLearnEnroll ? window.GBLearnEnroll.init({
    t: t,
    getCourses: function(){ return courses; },
    post: apiCall,
    icon: learnIcon,
    showModal: showModal,
    hideModal: hideModal,
    loadCourses: loadCourses,
    loadProgress: loadProgress
}) : null;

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
    if (_learnEnroll) _learnEnroll.renderContinue();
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

function showModal(id){var el=document.getElementById(id);if(el)el.style.display='flex'}

function hideModal(id){var el=document.getElementById(id);if(el)el.style.display='none'}

function loadAll(){loadCourses();loadCertifications();loadProgress()}

window._learnApp={switchTab:switchTab,previewCourse:function(id){if(_learnEnroll)_learnEnroll.previewCourse(id);},enrollCourse:function(){if(_learnEnroll)_learnEnroll.enrollCourse();},explainLesson:function(){if(_learnEnroll)_learnEnroll.explainLesson();},createContent:createContent,cancelDraft:cancelDraft,requestAiSuggestion:requestAiSuggestion,applyAiSuggestion:applyAiSuggestion,saveDraft:saveDraft,publishContent:publishContent,showModal:showModal,hideModal:hideModal,loadCourses:loadCourses,loadCertifications:loadCertifications,loadProgress:loadProgress,loadAll:loadAll};
loadAll();
})();

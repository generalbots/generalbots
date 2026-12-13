"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("learn");
(function(){
var courses=[];
var certifications=[];
var progress={};
var currentTab='courses';
var selectedCourse=null;
var enrolling=false;

function escapeText(value){
    var el=document.createElement('span');
    el.textContent=String(value==null?'':value);
    return el.innerHTML;
}

function enrollment(course){
    return (progress.enrollments||[]).find(function(row){return row.course_id===course.id});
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

async function apiCall(url,options){
    try{
        options=Object.assign({credentials:'same-origin',cache:'no-store'},options);
        options.headers=Object.assign({Accept:'application/json'},options.headers);
        if(options.method && options.method!=='GET'){
            var token=document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if(token)options.headers['X-CSRF-Token']=decodeURIComponent(token[1]);
        }
        var request=(window.GBSession&&typeof window.GBSession.fetch==='function')
            ? window.GBSession.fetch(url,options)
            : fetch(url,options);
        var r=await request;
        if(!r.ok)throw new Error('HTTP '+r.status);
        var t=await r.text();
        return t?JSON.parse(t):null;
    }catch(e){showFeedback('API error: '+e.message,'error');return null}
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
        var row=enrollment(c);
        var pct=row&&row.status==='completed'?100:0;
        return '<div class="learn-app-card" onclick="window._learnApp.previewCourse(\''+c.id+'\')">'
            +'<div class="learn-app-card-header"><span class="learn-app-card-icon" aria-hidden="true">'+learnIcon(c.icon,'book',18)+'</span><span class="learn-app-card-title">'+escapeText(c.title)+'</span><span class="learn-app-badge '+diffClass+'">'+escapeText(c.difficulty)+'</span></div>'
            +'<div class="learn-app-card-desc">'+escapeText(c.description)+'</div>'
            +'<div class="learn-app-card-meta"><span>'+Number(c.duration_minutes||0)+' min</span></div>'
            +(pct>0?'<div class="learn-app-progress"><div class="learn-app-progress-fill" style="width:'+pct+'%"></div></div>':'')
            +'<div class="learn-app-card-actions"><button class="learn-app-btn learn-app-btn-primary" onclick="event.stopPropagation();window._learnApp.previewCourse(\''+c.id+'\')">'+(pct===100?'Completed':row?'Enrolled':'Start Course')+'</button></div>'
            +'</div>';
    }).join('');
}

function renderCertifications(){
    var grid=document.getElementById('la-certs-grid');
    if(!grid)return;
    if(certifications.length===0){grid.innerHTML='<div class="learn-app-empty" role="status" aria-live="polite"><div class="learn-app-empty-icon" aria-hidden="true">'+learnIcon(null,'trophy',34)+'</div><h3>No Certifications</h3><p>Complete courses to earn certifications</p></div>';return}
    grid.innerHTML=certifications.map(function(c){
        var isEarned=c.earned===true;
        return '<div class="learn-app-card">'
            +'<div class="learn-app-card-header"><span class="learn-app-card-icon" aria-hidden="true">'+learnIcon(null,isEarned?'trophy':'clipboard',18)+'</span><span class="learn-app-card-title">'+escapeText(c.name)+'</span><span class="learn-app-badge '+(isEarned?'earned':'available')+'">'+(isEarned?'Earned':'Available')+'</span></div>'
            +'<div class="learn-app-card-desc">'+escapeText(c.description)+'</div>'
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
    if(data){progress=data||{};updateStats();renderProgress();renderCourses()}
}

function previewCourse(courseId){
    selectedCourse=courses.find(function(c){return c.id===courseId});
    if(!selectedCourse)return;
    var title=document.getElementById('la-preview-title');
    var body=document.getElementById('la-preview-body');
    if(title)title.textContent=selectedCourse.title||'Course Preview';
    if(body){
        body.innerHTML='<div style="margin-bottom:16px"><span class="learn-app-badge '+escapeText(selectedCourse.difficulty||'beginner')+'">'+escapeText(selectedCourse.difficulty||'beginner')+'</span> <span style="margin-left:8px;font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">'+Number(selectedCourse.duration_minutes||0)+' min</span></div>'
            +'<p style="font-size: var(--id-text-sm);line-height:1.6;color:var(--text-secondary,var(--id-muted))">'+escapeText(selectedCourse.description)+'</p>'
            +(selectedCourse.features?'<div style="margin-top:16px"><h4 style="font-size: var(--id-text-xs);font-weight:600;margin:0 0 8px 0">Features</h4><div style="display:flex;flex-direction:column;gap:4px">'+(selectedCourse.features||[]).map(function(f){return '<div style="font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">'+learnIcon(null,'check',13)+' '+f+'</div>'}).join('')+'</div></div>':'');
    }
    var button=document.querySelector('#la-preview-modal .learn-app-btn-primary');
    if(button)button.hidden=!!enrollment(selectedCourse);
    showModal('la-preview-modal');
}

async function enrollCourse(){
    if(!selectedCourse||enrolling||enrollment(selectedCourse))return;
    var course=selectedCourse;
    enrolling=true;
    try{
        var data=await apiCall('/api/learn/courses/'+encodeURIComponent(course.id)+'/enroll',{method:'POST'});
        if(data){
            if(selectedCourse===course)hideModal('la-preview-modal');
            showFeedback('Enrolled successfully','success');
            await loadProgress();
        }
    }finally{enrolling=false}
}

function createContent(type){
    var title=document.getElementById('la-content-title');
    var desc=document.getElementById('la-content-desc');
    var typeEl=document.getElementById('la-content-type');
    if(title)title.value='';
    if(desc)desc.value='';
    if(typeEl)typeEl.value=type||'lesson';
    showFeedback('Content editor ready for: '+type,'success');
}

async function aiAssist(){
    showFeedback('AI assist is analyzing your content...','success');
    var data=await apiCall('/api/learn/ai-assist',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({title:document.getElementById('la-content-title').value,description:document.getElementById('la-content-desc').value})});
    if(data&&data.suggestion){
        var desc=document.getElementById('la-content-desc');
        if(desc)desc.value=data.suggestion;
        showFeedback('AI suggestion applied','success');
    }
}

async function saveDraft(){
    var title=document.getElementById('la-content-title').value;
    var desc=document.getElementById('la-content-desc').value;
    var type=document.getElementById('la-content-type').value;
    if(!title){showFeedback('Title is required','error');return}
    var data=await apiCall('/api/learn/content',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({title:title,description:desc,type:type,status:'draft'})});
    if(data){showFeedback('Draft saved','success')}
}

async function publishContent(){
    var title=document.getElementById('la-content-title').value;
    var desc=document.getElementById('la-content-desc').value;
    var type=document.getElementById('la-content-type').value;
    if(!title){showFeedback('Title is required','error');return}
    var data=await apiCall('/api/learn/content',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({title:title,description:desc,type:type,status:'published'})});
    if(data){showFeedback('Content published','success')}
}

function showModal(id){var el=document.getElementById(id);if(el)el.style.display='flex'}
function hideModal(id){var el=document.getElementById(id);if(el)el.style.display='none'}

function loadAll(){loadCourses();loadCertifications();loadProgress()}

window._learnApp={switchTab:switchTab,previewCourse:previewCourse,enrollCourse:enrollCourse,createContent:createContent,aiAssist:aiAssist,saveDraft:saveDraft,publishContent:publishContent,showModal:showModal,hideModal:hideModal,loadCourses:loadCourses,loadCertifications:loadCertifications,loadProgress:loadProgress,loadAll:loadAll};
loadAll();
})();

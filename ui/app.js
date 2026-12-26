
(()=>{
"use strict";
const $=s=>document.querySelector(s);
const $$=s=>[...document.querySelectorAll(s)];
const ipc=(action,p={})=>window.ipc?.postMessage(JSON.stringify({action,...p}));
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const glyphs={
 arrows:'M3 7h17m-5-5 5 5-5 5M21 17H4l5-5m-5 5 5 5',
 clock:'M3 11a9 9 0 1 1 2.4 7.1M3 5v6h6m3-4v5l3 2',
 gear:'M9.6 3.9 10.1 2h3.8l.5 1.9 2 .86 1.78-.9 2.7 2.7-.98 1.82.85 2 2 .47v3.55l-2 .55-.85 1.99.98 1.8-2.7 2.71-1.78-.93-2 .81-.5 1.8h-3.8l-.5-1.8-2-.81-1.78.93-2.7-2.71.98-1.8-.85-1.99-2-.55v-3.55l2-.47.85-2-.98-1.82 2.7-2.7 1.78.9 2-.86ZM15.6 12.5a3.6 3.6 0 1 1-7.2 0 3.6 3.6 0 1 1 7.2 0',
 minus:'M4 12h16',square:'M4 4h16v16H4Z',restore:'M8 7V3h13v13h-4M3 7h14v14H3Z',x:'M5 5l14 14M5 19 19 5',
 filePlus:'M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zm0 0v6h6M9 15h6m-3-3v6',
 file:'M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zm0 0v6h6M8 13h8M8 17h5',
 folder:'M2 7V6a2 2 0 0 1 2-2h5l2.7 3H20a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2zm.3 3h19.4',
 pen:'m14 5 5 5m-3-7a2.1 2.1 0 0 1 3 0l2 2a2.1 2.1 0 0 1 0 3L9 20l-7 2 2-7Z',
 lock:'M5 12q0-2 2-2h10q2 0 2 2v7q0 2-2 2H7q-2 0-2-2zm3-2V7a4 4 0 1 1 8 0v3M12 14v3',
 refresh:'M20 9A8.4 8.4 0 0 0 5 6m15-3v6h-6M4 15a8.4 8.4 0 0 0 15 3M4 21v-6h6',
 pc:'M2 5q0-2 2-2h16q2 0 2 2v11q0 2-2 2H4q-2 0-2-2zm10 13v3m-5 0h10',
 radio:'M9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0M6.7 6.7a7.5 7.5 0 0 0 0 10.6m10.6-10.6a7.5 7.5 0 0 1 0 10.6M4 4a11 11 0 0 0 0 16M20 4a11 11 0 0 1 0 16',
 plus:'M4 12h16M12 4v16', next:'m9 5 7 7-7 7',open:'M5 19 19 5M6 5h13v13',
 arrowUp:'M12 21V3M4 11l8-8 8 8',arrowDown:'M12 3v18M4 13l8 8 8-8',
 play:'m6 4 13 8-13 8Z',pause:'M8 5v14m8-14v14',check:'m4 12 5 5L20 6',
 send:'M21 3 3 10l8 3 3 8zm0 0L11 13'
};
const icon=k=>`<svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${glyphs[k]}"/></svg>`;
for(const e of $$('[data-icon]'))e.outerHTML=icon(e.dataset.icon);
const colors=['blue','violet','mint','sun','rose','ice'];
function avatar(id){
 const style=colors.includes(id)?id:'blue';
 const pic=typeof id==='string' && id.length>300 && id.length<12000 && /^\/9j\/[a-zA-Z0-9+/=]+$/.test(id);
 return `<span class="pic ${style}">${pic?`<img alt="" src="data:image/jpeg;base64,${id}">`:icon('pc')}</span>`;
}
function bytes(n){
 let i=0;
 while(n>=1024&&i<6){n/=1024;i++}
 return n.toLocaleString('ru-RU',{maximumFractionDigits:n>=100?0:1})+' '+['Б','КБ','МБ','ГБ','ТБ','ПБ','ЭБ'][i];
}
function eta(j){
 if(j.rate<=0||j.done>=j.total)return '';
 const sec=Math.ceil((j.total-j.done)/j.rate);
 return ` · ${sec>3600?Math.ceil(sec/3600)+' ч':sec>60?Math.ceil(sec/60)+' мин':sec+' с'}`;
}
function put(s,html){let el=$(s);if(el && el._html!==html){el.innerHTML=html;el._html=html}}
function ico(a,k,label,id=''){return `<button class="ico" data-do="${a}" data-id="${esc(id)}" title="${esc(label)}" aria-label="${esc(label)}">${icon(k)}</button>`}
let data={me:{name:'',avatar:'blue',inbox:''},ips:[],jobs:[],peers:[]};
let page='home',filter='all',mode='',selection=[],peer='',editing={},verifyId='',timer,toastTimer,checked=false;
const finished=j=>['done','declined','cancelled'].includes(j.state);
const byId=id=>data.jobs.find(j=>j.id===id);
const toast=msg=>{clearTimeout(toastTimer);$('#toast').textContent=msg;$('#toast').hidden=false;toastTimer=setTimeout(()=>$('#toast').hidden=true,4600)};
const empty=(k,title,sub)=>`<div class="empty"><div class="radar">${icon(k)}<span></span></div><strong>${title}</strong><p>${sub}</p></div>`;
const isOnline=()=>data.ips.length>0;
const noPeers=()=>empty('radio',isOnline()?'Поиск устройств…':'Нет подключения',isOnline()?'Запустите Orbit на втором ПК в той же сети':'Подключитесь к домашней сети по Wi-Fi или кабелю');
function peerList(pick){
 return data.peers.map(p=>`<button class="entry ${pick&&peer===p.id?'picked':''}" data-do="peer" data-id="${esc(p.id)}">${avatar(p.avatar)}<div><strong class="trunc">${esc(p.name)}</strong><small>${esc(p.ip)}</small></div>${icon(pick&&peer===p.id?'check':'next')}</button>`).join('');
}
function jobHTML(j){
 const done=finished(j),err=j.state==='error',ver=j.state==='verify';
 const status={waiting:j.sending?'Ожидание устройства':'Ожидание отправителя',verify:j.consent?'Ждём подтверждения':'Сверьте код',done:j.sending?'Отправлено':'Получено',cancelled:'Отменено',declined:'Отклонено',error:'Ошибка',running:j.sending?'Отправка':'Получение'};
 const paused=!done&&(j.paused||j.remotePaused);
 const label=paused?(j.paused?'На паузе':'Пауза на другом ПК'):status[j.state];
 const pct=j.total?Math.min(j.done/j.total*100,100):0;
 const date=new Date(j.time).toLocaleString('ru-RU',{day:'numeric',month:'short',hour:'2-digit',minute:'2-digit',year:'numeric'});
 let tools='';
 if(done){
    if(j.state==='done'&&!j.sending)tools=ico('open','folder','Открыть папку',j.id);
 }else{
    if(ver)tools=`<button class="soft" data-do="showCode" data-id="${j.id}">Код</button>`;
    else if(!err||j.sending)tools=err||j.paused?ico('resume',err?'refresh':'play',err?'Повторить':'Продолжить',j.id):ico('pause','pause','Приостановить',j.id);
    tools+=ico('cancel','x','Отменить передачу',j.id);
 }
 return `<article class="panel job ${paused?'paused':''}"><div class="job-head">
   <span class="tile">${icon(j.sending?'arrowUp':'arrowDown')}</span>
   <div class="grow"><strong class="trunc" title="${esc(j.title)}">${esc(j.title)}</strong><div class="meta trunc">${j.sending?'Кому':'От кого'} · ${esc(j.peer)} · ${bytes(j.total)}${done?' · '+date:''}</div></div>
   <span class="state ${j.state}">${j.state==='done'?icon('check'):''}${label}</span>${tools}</div>
   ${err?`<div class="note">${esc(j.message)}</div>`:''}
   ${!done&&!ver?`<div class="track"><div style="width:${pct.toFixed(2)}%"></div></div><div class="job-footer"><span class="trunc" title="${esc(j.current)}">${esc(j.current)||`${bytes(j.done)} из ${bytes(j.total)}`}</span><span>${j.rate&&!paused?bytes(j.rate)+'/с'+eta(j)+' · ':''}${pct.toFixed(1).replace('.',',')} %</span></div>`:''}
 </article>`;
}
function render(){
 const active=data.jobs.filter(j=>!finished(j));
 $('#badge').hidden=!active.length;
 $('#status').textContent=isOnline()?'Локальная сеть':'Сеть недоступна';
 $('.online').classList.toggle('offline',!isOnline());
 $('#count').textContent=data.peers.length;
 put('[data-do="max"]',icon(data.maximized?'restore':'square'));
 put('#peers',data.peers.length?peerList(false):noPeers());
 const ip=esc(data.ips.join(' · ')||'Нет подключения');
 put('#self',`<div class="person">${avatar(data.me.avatar)}<div><h3 class="trunc" title="${esc(data.me.name)}">${esc(data.me.name)}</h3><small class="trunc" title="${ip}">${ip}</small></div></div>
 <div class="place"><span class="tile">${icon('folder')}</span><div><strong>Папка приёма</strong><small title="${esc(data.me.inbox)}" class="trunc">${esc(data.me.inbox)}</small></div>${ico('open','open','Открыть папку приёма')}</div>`);
 put('#active',(data.busy?'<div class="panel">Подготовка файлов…</div>':'')+active.map(jobHTML).join(''));
 if(page==='history'){
   const shown=data.jobs.filter(j=>finished(j)&&(filter==='all'||j.sending===(filter==='out')));
   put('#archive',shown.length?shown.map(jobHTML).join(''):empty('clock','Здесь пока пусто','Завершённые и отменённые передачи появятся в истории'));
 }
}
function go(where){
 page=where;$('#home').hidden=page!=='home';$('#history').hidden=page!=='history';
 for(const el of $$('nav button'))el.classList.toggle('active',el.dataset.do===page);
 $('#scroll').scrollTop=0;render();
}
function modal(kind,title,html,close='dismiss'){
 mode=kind;$('#shade').hidden=false;
 $('#modal').innerHTML=`<div class="modal-head"><h2>${title}</h2>${ico(close,'x','Закрыть')}</div>`+html;
}
function dismiss(){mode='';$('#shade').hidden=true;$('#modal').innerHTML=''}
function settings(){
 editing={...data.me};ipc('edit');
 modal('settings','Настройки',`<div class="row profile-pic"><div id="preview"></div><div><div class="swatches"></div><button class="link" data-do="upload">Загрузить фотографию</button></div></div>
 <label class="field" for="nickname">Имя компьютера</label>
 <input id="nickname" maxlength="32" value="${esc(data.me.name)}" placeholder="Например, Ноутбук" autocomplete="off" spellcheck="false">
 <div class="field">Папка приёма</div><button class="entry soft" data-do="location">${icon('folder')}<span class="grow trunc" id="location"></span>${icon('next')}</button>
 <div class="hint">Имя и аватар видны другим устройствам в локальной сети. Для передачи нужно подтверждение обоих участников.</div>
 <div class="actions"><button class="soft" data-do="dismiss">Отмена</button><button class="primary" data-do="save">Сохранить</button></div>`);
 updateEditor();
}
function updateEditor(){
 if(mode!=='settings')return;
 put('#preview',avatar(editing.avatar));
 const labels=['Синий','Сиреневый','Бирюзовый','Оранжевый','Розовый','Серый'];
 put('.swatches',colors.map((c,i)=>`<button title="${labels[i]}" class="pic ${c} ${editing.avatar===c?'chosen':''}" data-do="color" data-id="${c}"></button>`).join(''));
 $('#location').textContent=editing.inbox;$('#location').title=editing.inbox;
}
function compose(){
 modal('compose','Новая передача',`<div id="selection" class="selected-list"></div>
 <div class="row add"><button data-do="files" class="link">${icon('filePlus')}Файлы</button><button data-do="folder" class="link">${icon('folder')}Папка</button></div>
 <div class="field">Получатель</div><div class="peer-list"></div>
 <div class="actions"><button data-do="clear" class="soft">Отмена</button><button class="primary" data-do="send">${icon('send')}Отправить</button></div>`,'clear');
 put('#selection',selection.map((p,i)=>`<div class="entry"><span class="tile">${icon(p.dir?'folder':'file')}</span><div><strong class="trunc" title="${esc(p.name)}">${esc(p.name)}</strong><small>${p.dir?'Папка':bytes(p.size||0)}</small></div>${ico('unpick','x','Убрать из списка',i)}</div>`).join('')||'<p>Добавьте файлы или папку для отправки.</p>');
 composePeers();
}
function composePeers(){
 if(!data.peers.some(p=>p.id===peer))peer='';
 if(!peer&&data.peers.length===1)peer=data.peers[0].id;
 put('.peer-list',data.peers.length?peerList(true):noPeers()+'<button class="link" data-do="probe">Добавить по IP</button>');
 $('[data-do=send]').disabled=!selection.length||!peer||data.busy;
}
function showCode(j){
 verifyId=j.id;
 modal('verify',j.sending?'Сверьте код':'Входящая передача',`
 <div class="entry"><span class="tile">${icon(j.sending?'arrowUp':'arrowDown')}</span><div><strong class="trunc">${esc(j.peer)}</strong><small title="${esc(j.title)}" class="trunc">${esc(j.title)}</small></div></div>
 <p>Всего объектов — ${j.count}. Объём — ${bytes(j.total)}.</p>
 <div class="pin">${esc(j.code.slice(0,3))} ${esc(j.code.slice(3))}</div>
 <p>Проверьте, что на обоих экранах один и тот же код. Если цифры отличаются, отклоните передачу.</p>
 ${j.sending?'':`<div class="hint trunc" title="${esc(j.folder)}">Сохранить в ${esc(j.folder)}</div>`}
 <div class="actions"><button class="soft" data-do="decline">Отклонить</button>
 <button class="primary" data-do="confirm" data-code="${esc(j.code)}" ${j.consent?'disabled':''}>${j.consent?'Ждём второй ПК…':j.sending?'Код совпадает':'Принять'}</button></div>`);
}
function probe(){
 modal('probe','Добавить по IP',`<p>Введите адрес из раздела «Этот компьютер» на другом устройстве.</p><label for="ip" class="field">Локальный IPv4-адрес</label><input id="ip" placeholder="192.168.1.15" maxlength="15" autocomplete="off"><div class="actions"><button data-do="dismiss" class="soft">Отмена</button><button class="primary" data-do="search">Найти устройство</button></div>`);
 $('#ip').focus();
}
function confirmBox(title,body,action,id,button){
 modal('alert',title,`<p>${body}</p><div class="actions"><button class="soft" data-do="dismiss">Назад</button><button class="danger" data-do="${action}" data-id="${id}">${button}</button></div>`);
}

let hiddenCodes=new Set();
function closeModal(){
 if(mode==='verify')hiddenCodes.add(verifyId);
 if(mode==='compose'){ipc('clear');selection=[];peer=''}
 const old=mode;dismiss();
 if(old==='probe'&&selection.length)compose();
}
function verifyModal(){
 const j=byId(verifyId);
 if(mode==='verify'){
   if(!j||j.state!=='verify')dismiss();
   else if($('#modal [data-code]')?.dataset.code!==j.code || $('#modal [data-code]')?.disabled!==j.consent)showCode(j);
 }
 if(!mode){
   const next=data.jobs.find(t=>t.state==='verify'&&!hiddenCodes.has(t.id));
   if(next){go('home');showCode(next)}
 }
}
window.orbitState=snap=>{
 const old=data;data=snap;
 for(const j of data.jobs){
   const prev=old.jobs.find(t=>t.id===j.id);
   if(prev&&!finished(prev)&&finished(j))toast(({declined:'Передача отклонена',cancelled:'Передача отменена',done:j.sending?'Файлы отправлены':'Файлы получены'})[j.state]);
   if(prev?.state==='verify'&&j.state!=='verify')hiddenCodes.delete(j.id);
 }
 if(data.notice)toast(data.notice);
 render();
 if(mode==='compose')composePeers();
 verifyModal();
 if(snap.check&&!checked){
   checked=true;
   const report=()=>ipc('check',{ready:$('.ring').naturalWidth>0&&$('.brand img').naturalWidth>0&&$('#self h3')?.textContent===snap.me.name,style:getComputedStyle($('.hero')).height,width:innerWidth,height:innerHeight});
   if(document.readyState==='complete')report();else addEventListener('load',report,{once:true});
 }
};
window.orbitEvent=e=>{
 if('drag' in e)$('#drop').hidden=!e.drag;
 if(e.closing)confirmBox('Закрыть Orbit?','Передачи прервутся. После запуска Orbit на обоих компьютерах нажмите «Продолжить» у отправителя.','exit','','Закрыть');
 if(e.avatar){editing.avatar=e.avatar;updateEditor()}
 if(e.inbox){editing.inbox=e.inbox;updateEditor()}
 if(e.saved){dismiss();toast('Настройки сохранены')}
 if(e.probed){closeModal();toast('Запрос отправлен. Проверьте список устройств.')}
 if(e.selected){
   selection=e.selected;
   if(selection.length)compose();
   else if(mode==='compose')dismiss();
 }
 if(e.sent){peer='';dismiss();go('home')}
 ipc('tick');
};
document.addEventListener('click',ev=>{
 const b=ev.target.closest('button');
 if(!b){if(ev.target.id==='shade'&&mode!=='compose'){closeModal();verifyModal()}return}
 const a=b.dataset.do,id=b.dataset.id;
 if(!a)return;
 switch(a){
   case 'home':case 'history':go(a);break;
   case 'in':case 'out':case 'all':filter=a;$$('.filters button').forEach(t=>t.classList.toggle('chosen',t===b));render();break;
   case 'dismiss':closeModal();verifyModal();break;
   case 'settings':settings();break;
   case 'color':editing.avatar=id;updateEditor();break;
   case 'save':ipc('save',{name:$('#nickname').value,avatar:editing.avatar});break;
   case 'peer':peer=id;if(mode==='compose')composePeers();else compose();break;
   case 'probe':probe();break;
   case 'search':ipc('probe',{ip:$('#ip').value.trim()});break;
   case 'refresh':
      b.classList.remove('spin');void b.offsetWidth;b.classList.add('spin');ipc('refresh');
      clearTimeout(timer);timer=setTimeout(()=>{if(!data.peers.length)toast('Устройств пока нет. Проверьте сеть и разрешения Orbit в брандмауэре Windows.')},2600);break;
   case 'send':ipc('send',{id:peer});b.disabled=true;break;
   case 'clear':closeModal();break;
   case 'unpick':ipc(a,{index:Number(id)});break;
   case 'showCode':if(byId(id))showCode(byId(id));break;
   case 'confirm':ipc('confirm',{id:verifyId,code:b.dataset.code});break;
   case 'decline':hiddenCodes.add(verifyId);ipc('cancel',{id:verifyId});dismiss();break;
   case 'cancel':confirmBox('Отменить передачу?','Передать файлы позже можно будет заново. Полученная часть останется в папке приёма с окончанием .partial.','stop',id,'Отменить передачу');break;
   case 'stop':ipc('cancel',{id});dismiss();break;
   default:ipc(a,{id});
 }
});
document.addEventListener('keydown',e=>{
 if(e.key==='Escape'){closeModal();verifyModal()}
 if(e.key==='Enter'&&e.target.tagName==='INPUT'){
   if(mode==='settings')$('[data-do=save]').click();
   if(mode==='probe')$('[data-do=search]').click();
 }
});
document.addEventListener('contextmenu',e=>{if(e.target.tagName!=='INPUT')e.preventDefault()});
function edge(e){
 if(data.maximized)return '';
 return (e.clientY<5?'n':e.clientY>innerHeight-6?'s':'')+(e.clientX<5?'w':e.clientX>innerWidth-6?'e':'');
}
document.addEventListener('mousemove',e=>{const d=edge(e);document.body.style.cursor=d?d+'-resize':''});
document.addEventListener('mousedown',e=>{
 if(e.button!==0)return;
 const dir=edge(e);
 if(dir)ipc('resize',{dir});
 else if(e.target.closest('#top')&&!e.target.closest('button,nav')){
   if(e.detail===2)ipc('max');else ipc('move');
 }
});
ipc('tick',{initial:true});
setInterval(()=>ipc('tick'),330);
})();

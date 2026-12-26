
(()=>{
"use strict";
const $=s=>document.querySelector(s);
const $$=s=>[...document.querySelectorAll(s)];
const ipc=(action,p={})=>window.ipc?.postMessage(JSON.stringify({action,...p}));
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
// Each control has one outline and, when needed, a secondary detail.
const glyphs={
 arrows:['M3 9h15a2 2 0 0 0 2-2L16 3m4 4-4 4','M21 15H6a2 2 0 0 0-2 2l4 4m-4-4 4-4'],
 clock:['M3.3 8.5a9.3 9.3 0 1 1-.2 6.5M3 3.8v5.3h5.3','M12 6.8v5.4l3.8 2.2'],
 gear:['M4.6 7.6 6 5.3l2.2.3 1.5-.9.8-2.1h3l.8 2.1 1.5.9 2.2-.3 1.5 2.4-.9 2.1.3 1.6 1.8 1.5-.6 2.8-2.3.8-1 1.3.1 2.3-2.7 1.2-1.6-1.5h-1.2l-1.6 1.5-2.7-1.2.1-2.3-1-1.3-2.3-.8-.6-2.8 1.8-1.5.3-1.6Z','M15.3 12a3.3 3.3 0 1 1-6.6 0 3.3 3.3 0 1 1 6.6 0'],
 minus:['M4.8 12.5h14.4'],
 square:['M6 4.5h12a1.5 1.5 0 0 1 1.5 1.5v12a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 18V6A1.5 1.5 0 0 1 6 4.5Z'],
 restore:['M8 5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2M5 8h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2Z'],
 x:['M5.7 5.7 18.3 18.3M5.7 18.3 18.3 5.7'],
 filePlus:['M12 21H7a3 3 0 0 1-3-3V5a3 3 0 0 1 3-3h6.2L20 8.8V12m-7-9v4a2 2 0 0 0 2 2h4','M14 17.5h8m-4-4v8'],
 file:['M7 2.5h6.5L20 9v9.5a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3v-13a3 3 0 0 1 3-3ZM13 3v4a2 2 0 0 0 2 2h4','M8 13h8m-8 4h5'],
 folder:['M2 12V6.8A2.8 2.8 0 0 1 4.8 4h4.5l2.5 2.8H19a3 3 0 0 1 3 3v7.4a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3Z','M2.2 12h6.5q1 0 1.8-.9l1.2-1.2H22'],
 pen:['m14.8 4.2 5 5M3 21l1.1-5.3L16.6 3.2a2.1 2.1 0 0 1 3 0l1.2 1.2a2.1 2.1 0 0 1 0 3L8.3 19.9Z','M13 21h8'],
 lock:['M7.5 10V7a4.5 4.5 0 0 1 9 0v3M7 10h10a3 3 0 0 1 3 3v5a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3v-5a3 3 0 0 1 3-3Z','M12 14.5v2.3'],
 refresh:['M3.6 9a9 9 0 0 1 15-3l1.6 1.8m0-5v5h-5','M20.4 15a9 9 0 0 1-15 3l-1.6-1.8m0 5v-5h5'],
 pc:['M5 3.5h14a3 3 0 0 1 3 3V15a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3V6.5a3 3 0 0 1 3-3ZM8 21h8m-4-3v3','M9.8 14.6h4.4'],
 radio:['M10 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0M6 9a6.7 6.7 0 0 0 1.2 7.7m9.6-9.4A6.7 6.7 0 0 1 18 15','M3.2 6.6A10.4 10.4 0 0 0 5.4 20m13.2-16a10.4 10.4 0 0 1 2.2 13.4'],
 plus:['M4.6 12h14.8M12 4.6v14.8'],
 trash:['M3.5 6.5h17M9 6V4a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 4v2M5.5 7l1 12a2.5 2.5 0 0 0 2.5 2.3h6a2.5 2.5 0 0 0 2.5-2.3l1-12','M10 10.5v6.8m4-6.8v6.8'],
 next:['m9 6 5.4 5.4a.85.85 0 0 1 0 1.2L9 18'],
 open:['M13.5 3.5h7v7m-.4-6.6L11 13','M9 5H6a2.5 2.5 0 0 0-2.5 2.5V18A2.5 2.5 0 0 0 6 20.5h10.5A2.5 2.5 0 0 0 19 18v-3'],
 arrowUp:['M12 15V3m-5.5 5.5L12 3l5.5 5.5','M3.5 15.5v2a3 3 0 0 0 3 3h11a3 3 0 0 0 3-3v-2'],
 arrowDown:['M12 3v12m-5.5-5.5L12 15l5.5-5.5','M3.5 15.5v2a3 3 0 0 0 3 3h11a3 3 0 0 0 3-3v-2'],
 play:['M6.5 5.1a1.4 1.4 0 0 1 2.1-1.2l11 6.9a1.4 1.4 0 0 1 0 2.4l-11 6.9a1.4 1.4 0 0 1-2.1-1.2Z'],
 pause:['M6 5a1 1 0 0 1 1-1h1.5a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1ZM14.5 5a1 1 0 0 1 1-1H17a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-1.5a1 1 0 0 1-1-1Z'],
 check:['m3.8 12.2 5.1 5a1 1 0 0 0 1.4 0l10-10.4'],
 send:['m3.1 9.7 16.7-6.9a1.1 1.1 0 0 1 1.4 1.4l-6.9 16.7a1 1 0 0 1-1.9-.1l-2.3-6.9-6.9-2.3a1 1 0 0 1-.1-1.9Z','m10.1 13.9 7-7']
};
const icon=k=>`<svg aria-hidden="true" class="glyph glyph-${k}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"><path d="${glyphs[k][0]}"/>${glyphs[k][1]?`<path class="detail" d="${glyphs[k][1]}"/>`:''}</svg>`;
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
const noPeers=()=>empty('radio',isOnline()?'Поиск устройств…':'Нет подключения',isOnline()?'Откройте Orbita на втором ПК в этой сети':'Подключитесь к домашней сети по Wi-Fi или кабелю');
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
    tools+=ico('review','trash',j.state==='done'&&!j.sending?'Выбрать файлы для удаления':'Удалить запись из истории',j.id);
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
 $('[data-do="max"]').title=data.maximized?'Восстановить':'Развернуть';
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
   put('#archive',shown.length?shown.map(jobHTML).join(''):empty('clock','Передач пока нет','Здесь появятся завершённые и отменённые передачи'));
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
 <div class="hint">Другие пользователи Orbita в этой сети видят ваше имя и аватар. Передачу нужно подтвердить на обоих ПК.</div>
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
 <div class="drop-field">
   <div class="drop-hint">${icon('arrowUp')}${selection.length?'Перетащите сюда ещё файлы или папки':'Перетащите сюда файлы или папки'}</div>
   <div class="row add"><button data-do="files" class="link">${icon('filePlus')}Файлы</button><button data-do="folder" class="link">${icon('folder')}Папка</button></div>
 </div>
 <div class="field">Получатель</div><div class="peer-list"></div>
 <div class="actions"><button data-do="clear" class="soft">Отмена</button><button class="primary" data-do="send">${icon('send')}Отправить</button></div>`,'clear');
 put('#selection',selection.map((p,i)=>`<div class="entry"><span class="tile">${icon(p.dir?'folder':'file')}</span><div><strong class="trunc" title="${esc(p.name)}">${esc(p.name)}</strong><small>${p.dir?'Папка':bytes(p.size||0)}</small></div>${ico('unpick','x','Убрать из списка',i)}</div>`).join(''));
 composePeers();
}
function composePeers(){
 if(!data.peers.some(p=>p.id===peer))peer='';
 if(!peer&&data.peers.length===1)peer=data.peers[0].id;
 put('.peer-list',data.peers.length?peerList(true):noPeers()+'<button class="link" data-do="probe">Найти по IP</button>');
 $('[data-do=send]').disabled=!selection.length||!peer||data.busy;
}
function showCode(j){
 verifyId=j.id;
 modal('verify',j.sending?'Сверьте код':'Входящая передача',`
 <div class="entry"><span class="tile">${icon(j.sending?'arrowUp':'arrowDown')}</span><div><strong class="trunc">${esc(j.peer)}</strong><small title="${esc(j.title)}" class="trunc">${esc(j.title)}</small></div></div>
 <p>Объектов в передаче — ${j.count} · ${bytes(j.total)}</p>
 <div class="pin">${esc(j.code.slice(0,3))} ${esc(j.code.slice(3))}</div>
 <p>Сравните коды на двух экранах. Если хотя бы одна цифра отличается, отклоните передачу.</p>
 ${j.sending?'':`<div class="hint trunc" title="${esc(j.folder)}">Сохранить в ${esc(j.folder)}</div>`}
 <div class="actions"><button class="soft" data-do="decline">Отклонить</button>
 <button class="primary" data-do="confirm" data-code="${esc(j.code)}" ${j.consent?'disabled':''}>${j.consent?'Ждём ответа…':j.sending?'Код совпадает':'Принять'}</button></div>`);
}
function probe(){
 modal('probe','Найти по IP',`<p>Введите адрес из раздела «Мой компьютер» на другом устройстве.</p><label for="ip" class="field">Локальный IPv4-адрес</label><input id="ip" placeholder="192.168.1.15" maxlength="15" autocomplete="off"><div class="actions"><button data-do="dismiss" class="soft">Отмена</button><button class="primary" data-do="search">Найти устройство</button></div>`);
 $('#ip').focus();
}
function confirmBox(title,body,action,id,button){
 modal('alert',title,`<p>${body}</p><div class="actions"><button class="soft" data-do="dismiss">Назад</button><button class="danger" data-do="${action}" data-id="${id}">${button}</button></div>`);
}
function reviewDeletion({id,count,files}){
 const job=byId(id);
 if(!job||!finished(job)||mode)return;
 const many=files.length>1;
 const list=files.map(f=>`<label class="remove-entry">
   <input type="checkbox" value="${f.index}" ${many?'':'checked'}>${icon(f.dir?'folder':'file')}
   <span class="trunc" title="${esc(f.name)}">${esc(f.name)}</span><small>${f.dir?'Папка':bytes(f.size)}</small></label>`).join('');
 const body=files.length?`<p>Выбранные объекты будут безвозвратно удалены из папки приёма и из истории.</p>
   <div class="hint trunc" title="${esc(job.folder)}">${esc(job.folder)}</div>
   <div id="remove-options">${many?'<label class="select-all"><input id="select-all" type="checkbox">Выбрать все</label>':''}
   <div id="remove-list">${list}</div></div>`:
   `<p>Удалить «${esc(job.title)}» из истории? Файлы на компьютере останутся на месте.</p>`;
 modal('remove',files.length?'Удаление из загрузок':'Удалить запись?',body+
   `<div class="actions"><button class="soft" data-do="dismiss">Отмена</button>
    <button class="danger" data-do="deleteHistory" data-id="${esc(id)}" data-count="${count}" ${many?'disabled':''}>Удалить</button></div>`);
 if(!files.length)return;
 const boxes=$$('#remove-list input');
 const all=$('#select-all');
 const button=$('[data-do=deleteHistory]');
 $('#remove-options').onchange=ev=>{
   if(ev.target===all)for(const box of boxes)box.checked=all.checked;
   const n=boxes.filter(b=>b.checked).length;
   if(all){all.checked=n===boxes.length;all.indeterminate=n>0&&n<boxes.length}
   button.disabled=n===0;
   button.textContent=n&&many?`Удалить (${n})`:'Удалить';
 };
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
window.orbitaState=snap=>{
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
   const report=()=>ipc('check',{brand:$('.brand').textContent.trim(),title:document.title,ready:document.title==='Orbita'&&$('.brand').textContent.trim()==='Orbita'&&$('.ring').naturalWidth>0&&$('.brand img').naturalWidth>0&&$('#self h3')?.textContent===snap.me.name,style:getComputedStyle($('.hero')).height,width:innerWidth,height:innerHeight});
   if(document.readyState==='complete')report();else addEventListener('load',report,{once:true});
 }
};
window.orbitaEvent=e=>{
 const accept=!mode||mode==='compose';
 if('drag' in e)$('#drop').hidden=!e.drag||!accept;
 if(e.dropped){
   ipc('drop',{accept});
   if(!accept)toast('Сначала закройте открытое окно');
 }
 if(e.review)reviewDeletion(e.review);
 if(e.deleted){if(mode==='remove')dismiss();toast(e.files?'Удалено из загрузок и истории':'Запись удалена из истории')}
 if(e.closing)confirmBox('Закрыть Orbita?','Передачи прервутся. После запуска Orbita на обоих компьютерах нажмите «Продолжить» у отправителя.','exit','','Закрыть');
 if(e.avatar){editing.avatar=e.avatar;updateEditor()}
 if(e.inbox){editing.inbox=e.inbox;updateEditor()}
 if(e.saved){dismiss();toast('Настройки сохранены')}
 if(e.probed){closeModal();toast('Запрос отправлен. Проверьте список устройств.')}
 if(e.selected){
   selection=e.selected;
   if(selection.length||mode==='compose'&&!e.sent)compose();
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
      clearTimeout(timer);timer=setTimeout(()=>{if(!data.peers.length)toast('Устройств пока нет. Проверьте сеть и разрешения Orbita в брандмауэре Windows.')},2600);break;
   case 'send':ipc('send',{id:peer});b.disabled=true;break;
   case 'clear':closeModal();break;
   case 'deleteHistory':
      ipc(a,{id,count:Number(b.dataset.count),selected:$$('#remove-list input:checked').map(i=>Number(i.value))});break;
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

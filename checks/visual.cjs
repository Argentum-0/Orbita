
const {chromium}=require('playwright');
const {pathToFileURL}=require('url');
const output=process.env.ORBITA_CHECK_DIR||'checks/public-ui';
require('fs').mkdirSync(output,{recursive:true});
const assert=require('node:assert/strict');
(async()=>{
 const browser=await chromium.launch({channel:'msedge',headless:true});
 try{
 const page=await browser.newPage({viewport:{width:1120,height:770}});
 const errors=[];
 page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(()=>{window.calls=[];Object.defineProperty(window,'ipc',{value:Object.freeze({postMessage:s=>calls.push(JSON.parse(s))})})});
 await page.goto(pathToFileURL('ui/index.html').href);
 const initial={me:{name:"Домашний ПК",inbox:"C:\\Users\\User\\Downloads\\Orbita",avatar:'blue'},ips:['192.168.1.15'],jobs:[],peers:[],notice:'',maximized:false};
 const state=s=>page.evaluate(s=>window.orbitaState(s),s);
 const event=e=>page.evaluate(e=>window.orbitaEvent(e),e);
 const snap=async name=>{await page.screenshot({path:`${output}/${name}.png`});};
 const click=key=>page.locator(`[data-do="${key}"]:visible`).first().click({timeout:3000});
 await state(initial);
 assert.equal(await page.title(),'Orbita');
 assert.equal(await page.locator('.brand').innerText(),'Orbita');
 assert.ok(await page.evaluate(()=>[...document.images].every(i=>i.complete&&i.naturalWidth>0)));
 assert.ok(await page.evaluate(()=>[...document.querySelectorAll('svg path')].every(p=>p.getTotalLength()>0)));
 await snap("main");
 for(const [width,height] of [[740,510],[800,600],[1366,685],[1366,870],[1120,770]]){
   await page.setViewportSize({width,height});
   console.log(width,height,await page.evaluate(()=>[document.getElementById("scroll").scrollHeight,document.getElementById("scroll").clientHeight,document.getElementById("scroll").scrollWidth]));
   if(width===740||width===1366)await snap(`small-${height}`);
 }
 await click('settings');await snap("profile");
 await click("color");await page.fill('#nickname','test PC');await click("save");await event({saved:true});
 await click('history');await click('in');await click('all');await click('home');
 const peer={id:'a',name:'Ноутбук',avatar:'violet',ip:'192.168.1.16'};
 const live={...initial,peers:[peer]};
 await state(live);
 await event({selected:[{name:'Дизайн <01>',dir:true},{name:'Учебный проект.rar',dir:false,size:45727637565}]});
 await snap("send");
 await click("send");assert.equal(await page.evaluate(()=>window.calls.some(c=>c.action==='send'&&c.id==='a')),true);
 await event({selected:[],sent:true});
 const j={id:'x',sending:false,peer:peer.name,title:'Фотографии и ещё 1',total:1525362321,count:381,time:Date.now(),done:0,state:'verify',code:'864205',consent:false,folder:'C:\\Downloads\\Orbita\\test'};
 await state({...live,jobs:[j]});await snap("verify");await click("confirm");
 const running={...j,state:'running',approved:true,done:950000000,rate:65253456,current:'Фотографии/2026/Альбом.jpg'};
 await state({...live,jobs:[running]});await click('pause');await snap("running");
 await state({...live,jobs:[{...running,paused:true}]});await click('resume');
 await state({...live,jobs:[{...j,state:'done',done:j.total}]});await click('history');await snap('history');
 console.log('JS errors',errors);assert.deepEqual(errors,[]);
 console.log(await page.evaluate(()=>window.calls.map(c=>c.action).filter(s=>s!=='tick')));
 }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1});

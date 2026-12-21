'use strict';

const fs=require('fs');
const net=require('net');
const os=require('os');
const path=require('path');
const {spawn}=require('child_process');

const repo=path.resolve(__dirname,'..');
const workspace=path.dirname(repo);
const game=path.join(workspace,'nfsu2');
const browserArgument=process.argv[2];
const region=process.argv[3]||'E28';
const browserCandidates=[
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
];
// An explicitly supplied executable can live outside Node's readable sandbox;
// spawning it is the authoritative availability check in that case.
const browserPath=browserArgument||browserCandidates.find(candidate=>fs.existsSync(candidate));
if(!browserPath)throw new Error('No supported Chromium browser found; pass its executable path');

const required=[
  path.join(repo,'target','release','pcdrive.exe'),
  path.join(game,'TRACKS','L4RA.BUN'),
  path.join(game,'TRACKS','STREAML4RA.BUN'),
  path.join(workspace,'vita-build','Y0-stream.bin'),
];
for(const file of required)if(!fs.existsSync(file))throw new Error(`Required file is missing: ${file}`);

const delay=milliseconds=>new Promise(resolve=>setTimeout(resolve,milliseconds));
function freePort(){
  return new Promise((resolve,reject)=>{
    const server=net.createServer();
    server.once('error',reject);
    server.listen(0,'127.0.0.1',()=>{
      const port=server.address().port;
      server.close(error=>error?reject(error):resolve(port));
    });
  });
}
function capture(child){
  let text='';
  const append=chunk=>{text=(text+chunk.toString()).slice(-12000)};
  child.stdout?.on('data',append);
  child.stderr?.on('data',append);
  return()=>text;
}
async function waitForHealth(url,child){
  for(let attempt=0;attempt<240;attempt++){
    if(child.exitCode!==null)throw new Error(`asset loader exited with ${child.exitCode}`);
    try{if((await fetch(`${url}health`)).ok)return}catch(_error){}
    await delay(250);
  }
  throw new Error('asset loader did not become healthy');
}
async function waitForPage(debugPort,child){
  for(let attempt=0;attempt<240;attempt++){
    if(child.exitCode!==null)throw new Error(`browser exited with ${child.exitCode}`);
    try{
      const pages=await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
      const page=pages.find(item=>item.type==='page'&&item.webSocketDebuggerUrl);
      if(page)return page;
    }catch(_error){}
    await delay(250);
  }
  throw new Error('browser debugging page did not become available');
}
async function connectDebugger(url){
  const socket=new WebSocket(url),pending=new Map();
  let sequence=0;
  socket.addEventListener('message',event=>{
    const message=JSON.parse(event.data);
    const request=pending.get(message.id);
    if(!request)return;
    pending.delete(message.id);
    message.error?request.reject(new Error(message.error.message)):request.resolve(message.result);
  });
  await new Promise((resolve,reject)=>{
    socket.addEventListener('open',resolve,{once:true});
    socket.addEventListener('error',()=>reject(new Error('browser debugger connection failed')),{once:true});
  });
  return{
    call(method,params={}){
      return new Promise((resolve,reject)=>{
        const id=++sequence;
        pending.set(id,{resolve,reject});
        socket.send(JSON.stringify({id,method,params}));
      });
    },
    close(){socket.close()},
  };
}
async function waitForRuntime(debuggerClient,browser){
  const expression=`(()=>{
    const error=document.getElementById('error');
    const readout=document.getElementById('readout')?.textContent||'';
    const status=document.getElementById('status')?.textContent||'';
    const ready=typeof activeWorld!=='undefined'&&Boolean(activeWorld&&car&&carAsset);
    const spawnClear=!ready||typeof spawnClearanceAt!=='function'
      ?false:spawnClearanceAt(car.x,car.y,car.z,car.heading);
    return {ready,spawnClear,position:ready?[car.x,car.y,car.z]:null,
      readout,status,error:error&&getComputedStyle(error).display!=='none'?error.textContent:''};
  })()`;
  let last={readout:'',status:'',error:''};
  for(let attempt=0;attempt<360;attempt++){
    if(browser.exitCode!==null)throw new Error(`browser exited with ${browser.exitCode}`);
    const result=await debuggerClient.call('Runtime.evaluate',{expression,returnByValue:true});
    last=result.result?.value||last;
    if(last.error)throw new Error(last.error);
    if(last.ready&&!last.readout.includes('Loading original assets')){
      if(!last.spawnClear)throw new Error(`unsafe initial spawn at ${last.position}`);
      return last;
    }
    await delay(250);
  }
  throw new Error(`runtime did not become ready; status=${last.status}; readout=${last.readout}`);
}

async function verifyRouteReset(debuggerClient){
  const expression=`(()=>{
    const before=[car.x,car.y,car.z];
    car.x+=18;car.y+=11;car.z-=30;
    resetCar();
    const support=wheelSupportAt(car,1,2);
    const routePose=routeResetPose(car,6);
    return {before,after:[car.x,car.y,car.z],clear:spawnClearanceAt(car.x,car.y,car.z,car.heading),
      wheels:support.contacts.length,onRoute:Boolean(routePose),speed:Math.hypot(car.longitudinalSpeed,car.lateralSpeed),vz:car.vz};
  })()`;
  const result=await debuggerClient.call('Runtime.evaluate',{expression,returnByValue:true});
  const value=result.result?.value;
  if(!value?.clear||value.wheels!==4||!value.onRoute||value.speed!==0||value.vz!==0)
    throw new Error(`unsafe route reset: ${JSON.stringify(value)}`);
  return value;
}

async function verifyDriveFeatures(debuggerClient){
  const expression=`(()=>{
    const forwardBrake=PcDriveHandling.automaticDriveControls(
      {longitudinalSpeed:10,gear:2},{back:1},1/60);
    let automatic={longitudinalSpeed:0,gear:1,reverseMode:false,reverseHold:0};
    for(let index=0;index<8;index++)automatic={...automatic,
      ...PcDriveHandling.automaticDriveControls(automatic,{back:1},1/60)};
    const reverseRelease=PcDriveHandling.automaticDriveControls(
      {...automatic,longitudinalSpeed:-5,gear:-1},{},1/60);
    keys.add('Space');
    const keyboard=readDriveActions();
    keys.delete('Space');
    const oldMode=camera.mode;
    cycleCamera();
    const newMode=camera.mode;
    cycleCamera();
    materialDiagnostic=4;
    updateDiagnostic();
    drawCarForces();
    materialDiagnostic=0;
    updateDiagnostic();
    for(let index=0;index<120;index++)simulateCar(1/240);
    const telemetry={speed:document.getElementById('speed-value')?.textContent,
      gear:document.getElementById('gear-value')?.textContent,
      rpm:document.getElementById('rpm-value')?.textContent};
    const finiteState=[car.x,car.y,car.z,car.pitch,car.roll,car.vz,
      ...(car.suspensionOffsets||[])].every(Number.isFinite);
    return {forwardBrake,automatic,reverseRelease,keyboard,oldMode,newMode,
      forceDrawing:typeof drawCarForces==='function',cameraHeading:chaseHeading(1/60),
      telemetry,finiteState,mirroredWheelReady:Boolean(mirroredWheelAsset?.batches?.length),
      contactSelector:typeof PcDriveHandling.selectStableSurfaceContact==='function'};
  })()`;
  const result=await debuggerClient.call('Runtime.evaluate',{expression,returnByValue:true});
  if(result.exceptionDetails)throw new Error(`drive feature runtime exception: ${result.exceptionDetails.text}`);
  const value=result.result?.value;
  if(value?.forwardBrake?.serviceBrake!==1||value.forwardBrake.reverse
    ||!value.automatic?.reverseMode||value.automatic.throttle!==1
    ||value.reverseRelease?.serviceBrake!==1||value.reverseRelease.throttle!==0
    ||value.keyboard?.handbrake!==1||value.oldMode===value.newMode
    ||!value.forceDrawing||!Number.isFinite(value.cameraHeading)||!value.finiteState
    ||!value.mirroredWheelReady||!value.contactSelector
    ||value.telemetry?.speed===undefined||value.telemetry?.gear===undefined
    ||!value.telemetry?.rpm?.includes('rpm'))
    throw new Error(`drive feature smoke failed: ${JSON.stringify(value)}`);
  return value;
}

async function verifyKnownR33ElevatedRoad(debuggerClient){
  const expression=`(()=>{
    Object.assign(car,PcDriveHandling.resetState({x:-162.8,y:248.3,z:9.2,
      heading:175*Math.PI/180,pitch:1.5*Math.PI/180,roll:-.1*Math.PI/180,
      grounded:true,groundedWheels:4,surfaceTexture:0}));
    const start=wheelSupportAt(car,.48,.75);
    let maxAltitude=car.z,maxPitch=Math.abs(car.pitch),maxRoll=Math.abs(car.roll),
      minWheels=4,badOriginalContacts=0,maxRoadError=0;
    keys.add('KeyW');
    try{
      for(let index=0;index<600;index++){
        simulateCar(1/240);
        const wheelSupport=wheelSupportAt(car,.48,.75);
        maxAltitude=Math.max(maxAltitude,car.z);
        maxPitch=Math.max(maxPitch,Math.abs(car.pitch));
        maxRoll=Math.max(maxRoll,Math.abs(car.roll));
        minWheels=Math.min(minWheels,car.groundedWheels);
        if(Number.isFinite(wheelSupport.height))
          maxRoadError=Math.max(maxRoadError,Math.abs(car.z-wheelSupport.height));
        badOriginalContacts+=wheelSupport.wheels.filter(wheel=>
          wheel.contact?.kind==='original'&&wheel.contact.normal[2]<.9).length;
      }
    }finally{keys.delete('KeyW')}
    return {startHeight:start.height,startContacts:start.contacts.length,
      end:{x:car.x,y:car.y,z:car.z,pitch:car.pitch,roll:car.roll,
        vz:car.vz,wheels:car.groundedWheels},maxAltitude,maxPitch,maxRoll,
      minWheels,badOriginalContacts,maxRoadError};
  })()`;
  const result=await debuggerClient.call('Runtime.evaluate',{expression,returnByValue:true});
  if(result.exceptionDetails)throw new Error(`R33 elevated-road exception: ${result.exceptionDetails.text}`);
  const value=result.result?.value;
  if(value?.startContacts!==4||value.minWheels<3
    ||value.maxAltitude-value.startHeight>=1||value.maxPitch>=.18
    ||value.badOriginalContacts!==0||value.maxRoadError>=.4)
    throw new Error(`R33 elevated-road regression: ${JSON.stringify(value)}`);
  return value;
}

async function main(){
  const [serverPort,debugPort]=await Promise.all([freePort(),freePort()]);
  const url=`http://127.0.0.1:${serverPort}/`;
  const profile=fs.mkdtempSync(path.join(os.tmpdir(),'pcdrive-browser-smoke-'));
  const server=spawn(required[0],[
    '--serve',required[1],required[2],required[3],game,region,String(serverPort),
  ],{cwd:repo,windowsHide:true,stdio:['ignore','pipe','pipe']});
  const serverOutput=capture(server);
  let browser=null,browserOutput=()=>'',debuggerClient=null;
  try{
    await waitForHealth(url,server);
    browser=spawn(browserPath,[
      '--headless=new','--no-sandbox','--disable-extensions','--disable-background-networking',
      '--no-first-run','--no-default-browser-check',`--remote-debugging-port=${debugPort}`,
      `--user-data-dir=${profile}`,url,
    ],{cwd:repo,windowsHide:true,stdio:['ignore','pipe','pipe']});
    browserOutput=capture(browser);
    const page=await waitForPage(debugPort,browser);
    debuggerClient=await connectDebugger(page.webSocketDebuggerUrl);
    await debuggerClient.call('Runtime.enable');
    const state=await waitForRuntime(debuggerClient,browser);
    if(region==='R33'){
      const elevated=await verifyKnownR33ElevatedRoad(debuggerClient);
      console.log(`R33 elevated-road regression: ${elevated.minWheels}/4 minimum support, `
        +`${(elevated.end.z-elevated.startHeight).toFixed(2)} m road rise, no false incline`);
    }
    const reset=await verifyRouteReset(debuggerClient);
    const drive=await verifyDriveFeatures(debuggerClient);
    console.log(`${path.basename(browserPath)}: ${region} live runtime reached ready state`);
    console.log(`safe spawn: ${state.position.map(value=>Number(value).toFixed(2)).join(', ')}`);
    console.log(`safe route reset: ${reset.after.map(value=>Number(value).toFixed(2)).join(', ')}`);
    console.log(`controls/camera/force overlay: brake, reverse, handbrake, ${drive.newMode} chase ready`);
    console.log(state.status);
  }catch(error){
    console.error(error.message);
    const diagnostics=[serverOutput(),browserOutput()].filter(Boolean).join('\n');
    if(diagnostics)console.error(diagnostics.slice(-6000));
    process.exitCode=1;
  }finally{
    debuggerClient?.close();
    browser?.kill();
    server.kill();
    await delay(500);
    try{fs.rmSync(profile,{recursive:true,force:true})}catch(_error){}
  }
}

main().catch(error=>{console.error(error);process.exitCode=1});

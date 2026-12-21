'use strict';

const fs=require('fs');
const path=require('path');
const collision=require(path.join(__dirname,'..','static','pcdrive-collision.js'));

function assert(condition,message){
  if(!condition)throw new Error(message);
}

function triangleValues(triangles){
  return triangles.flat(2);
}

function layer(triangles,kind='synthetic'){
  return collision.prepareObstacleLayer(
    triangleValues(triangles),
    triangles.map((_,index)=>index),
    triangles.map((_,index)=>`${kind} ${index}`),
    kind,
  );
}

function emptyWorld(){
  return{
    collisionObstacleLayer:layer([],'original'),
    visualObstacleLayer:layer([],'visual'),
  };
}

function advance(world,car,dx,dy,z,mode='hybrid'){
  const result=collision.resolveBodyMotion(car,dx,dy,z,world,mode);
  car.x=result.x;
  car.y=result.y;
  return result;
}

function syntheticChecks(){
  const open=emptyWorld();
  const openCar={x:0,y:0,heading:0};
  for(let index=0;index<80;index++){
    const result=advance(open,openCar,.25,0,0);
    assert(!result.hit,'open traversal reported a collision');
    assert(result.travel<=.251,'open traversal gained distance');
  }
  assert(Math.abs(openCar.x-20)<1e-6,'open traversal was not linear');

  const wallTriangles=[
    [[2,-5,0],[2,5,0],[2,5,3]],
    [[2,-5,0],[2,5,3],[2,-5,3]],
  ];
  const wall={
    collisionObstacleLayer:layer(wallTriangles,'original'),
    visualObstacleLayer:layer([],'visual'),
  };
  const debugBuckets=collision.debugGeometry(wall.collisionObstacleLayer);
  assert(debugBuckets.flat().length===wallTriangles.length*9,
    'collision tattletale geometry lost or invented vertices');
  assert(debugBuckets.flat().every((value,index)=>value===triangleValues(wallTriangles)[index]),
    'collision tattletale geometry no longer aligns with collision input');
  const wallCar={x:0,y:0,heading:0};
  let greatestStep=0,wallHits=0;
  for(let index=0;index<40;index++){
    const result=advance(wall,wallCar,.25,0,0);
    greatestStep=Math.max(greatestStep,result.travel);
    wallHits+=Number(result.hit);
  }
  assert(wallHits>0,'wall traversal never registered impact');
  assert(wallCar.x<.2,'wall traversal tunneled through the wall');
  assert(greatestStep<=.271,'wall impact created extra travel energy');

  const fastWallCar={x:-3,y:0,heading:0};
  const fastWall=advance(wall,fastWallCar,8,0,0);
  assert(fastWall.hit&&fastWallCar.x<.2,
    'swept chassis crossed a thin wall during a long catch-up step');
  assert(fastWall.travel<=8.021,
    'swept wall impact created travel energy');

  // A thin horizontal rail can sit between the old fixed chassis slices. The
  // finite vertical body interval must catch it without filling a real gap.
  const thinRail=[
    [[2,-5,.55],[2,-.8,.55],[2,-.8,.75]],
    [[2,-5,.55],[2,-.8,.75],[2,-5,.75]],
    [[2,.8,.55],[2,5,.55],[2,5,.75]],
    [[2,.8,.55],[2,5,.75],[2,.8,.75]],
  ];
  const railLayer=collision.prepareObstacleLayer(
    triangleValues(thinRail),thinRail.map(()=>0),['synthetic rail'],'visual',[],[],[1],
  );
  assert(!collision.collisionAt(railLayer,2,1,.38,.72)
    &&!collision.collisionAt(railLayer,2,1,.92,.72),
  'thin-rail fixture unexpectedly intersects either legacy point slice');
  assert(collision.collisionAtVolume(railLayer,2,1,.18,1.18,.72)?.role===1,
    'finite chassis hull missed a rail between point slices');
  assert(!collision.collisionAtVolume(railLayer,2,0,.18,1.18,.72),
    'finite chassis hull sealed a deliberate rail opening');
  const roleGeometry=collision.debugGeometryByRole(railLayer);
  assert(roleGeometry[1].flat().length===thinRail.length*9
    &&roleGeometry[0].flat().length===0,
  'collision tattletale lost the rail role classification');

  const tunnelFloor=[
    [[-4,-4,0],[6,-4,0],[6,4,0]],
    [[-4,-4,0],[6,4,0],[-4,4,0]],
  ];
  const tunnelWall=[
    [[-4,2,0],[6,2,0],[6,2,3]],
    [[-4,2,0],[6,2,3],[-4,2,3]],
  ];
  const tunnelLayer=collision.prepareObstacleLayer(
    triangleValues([...tunnelFloor,...tunnelWall]),[],[],'visual',
    triangleValues(tunnelFloor),[{points:[[-3,0],[5,0]]}],
  );
  assert(tunnelLayer.triangles.length===2,
    'tunnel road floor became a body wall or its side wall was discarded');
  assert(collision.collisionAtVolume(tunnelLayer,0,2,.18,1.18,.72),
    'tunnel side wall is not solid');
  assert(!collision.collisionAtVolume(tunnelLayer,0,0,.18,1.18,.72),
    'tunnel driving corridor became blocked');

  const diagonalOriginal=[
    [[0,-2,0],[10,0,8],[0,2,0]],
  ];
  const unmatchedDiagonal=collision.prepareObstacleLayer(
    triangleValues(diagonalOriginal),[0],['unmatched original incline'],'original',
    triangleValues(tunnelFloor),[],
  );
  assert(unmatchedDiagonal.triangles.length===1,
    'an unmatched inclined original collision face became invisible ground');
  const matchedDiagonal=collision.prepareObstacleLayer(
    triangleValues(diagonalOriginal),[0],['matched original ramp'],'original',
    triangleValues(diagonalOriginal),[],
  );
  assert(matchedDiagonal.triangles.length===0,
    'an original incline matching visible drive geometry became a body wall');

  const seamLayer=collision.prepareObstacleLayer(
    triangleValues(wallTriangles),wallTriangles.map(()=>0),['road chunk seam'],'visual',
    triangleValues(tunnelFloor),[],[0],[1],
  );
  assert(!collision.collisionAtVolume(seamLayer,2,0,.18,1.18,.72),
    'a topology-internal road seam still blocked two supported sides');
  const oneSidedDrive=[
    [[-4,-4,0],[2,-4,0],[2,4,0]],
    [[-4,-4,0],[2,4,0],[-4,4,0]],
  ];
  const edgeLayer=collision.prepareObstacleLayer(
    triangleValues(wallTriangles),wallTriangles.map(()=>0),['real road edge'],'visual',
    triangleValues(oneSidedDrive),[],[0],[1],
  );
  assert(collision.collisionAtVolume(edgeLayer,2,0,.18,1.18,.72),
    'a genuine one-sided road boundary was opened as a seam');
  const ledgeFaces=[
    [[2,-5,-1],[2,5,-1],[2,5,.52]],
    [[2,-5,-1],[2,5,.52],[2,-5,.52]],
  ];
  const ledgeLayer=collision.prepareObstacleLayer(
    triangleValues(ledgeFaces),ledgeFaces.map(()=>0),['supported platform end'],'visual',
    triangleValues(oneSidedDrive),[],[0],[1],
  );
  const ledgeWorld={collisionObstacleLayer:layer([],'original'),visualObstacleLayer:ledgeLayer};
  const departing={x:.55,y:0,heading:0};
  const departure=collision.resolveBodyMotion(departing,1.1,0,0,ledgeWorld,'visual',
    {grounded:true,supportHeight:0});
  assert(!departure.hit&&departure.x>1.6,
    'a supported platform end blocked a car from departing into open air');
  const approaching={x:4.6,y:0,heading:Math.PI};
  const approachResult=collision.resolveBodyMotion(approaching,-2.4,0,0,ledgeWorld,'visual',
    {grounded:false,supportHeight:0});
  assert(approachResult.hit&&approachResult.x>4,
    `the directional ledge rule opened a platform wall from below/outside ${JSON.stringify(approachResult)}`);

  const railCap=[
    [[0,-.3,0],[0,.3,0],[0,.3,1]],
    [[0,-.3,0],[0,.3,1],[0,-.3,1]],
  ];
  const continuedRail=[
    [[0,0,0],[4,0,0],[4,0,1]],
    [[0,0,0],[4,0,1],[0,0,1]],
  ];
  const connectedRail=collision.prepareObstacleLayer(
    triangleValues([...railCap,...continuedRail]),[0,0,1,1],
    ['rail A end','rail B side'],'visual',[],[],[1,1],[0,0],
  );
  assert(connectedRail.topologyFiltered===2
    &&!collision.collisionAtVolume(connectedRail,0,.7,.18,.9,.5),
  'a connected guardrail end cap remained solid');
  const exposedRail=collision.prepareObstacleLayer(
    triangleValues(railCap),[0,0],['exposed rail end'],'visual',[],[],[1],[0],
  );
  assert(collision.collisionAtVolume(exposedRail,0,.7,.18,.9,.5),
    'a genuine exposed guardrail end was opened');

  const corner={
    collisionObstacleLayer:layer([
      ...wallTriangles,
      [[-5,2,0],[5,2,3],[5,2,0]],
      [[-5,2,0],[-5,2,3],[5,2,3]],
    ],'original'),
    visualObstacleLayer:layer([],'visual'),
  };
  const cornerCar={x:1.4,y:1.4,heading:Math.PI/4};
  const cornerResult=advance(corner,cornerCar,.25,.25,0);
  assert(cornerResult.travel<=Math.hypot(.25,.25)+.021,
    'overlapping wall faces launched the chassis');

  const flatDrive=[
    [[-4,-4,0],[6,-4,0],[6,4,0]],
    [[-4,-4,0],[6,4,0],[-4,4,0]],
  ];
  const openRoute=[{points:[[-2,0],[4,0]]}];
  for(const kind of ['original','visual']){
    const routedLayer=collision.prepareObstacleLayer(
      triangleValues(wallTriangles),
      wallTriangles.map((_,index)=>index),
      wallTriangles.map((_,index)=>`${kind} route wall ${index}`),
      kind,
      triangleValues(flatDrive),
      openRoute,
      kind==='visual'?[0]:[],
      kind==='visual'?[8]:[],
    );
    const routedWorld={
      collisionObstacleLayer:kind==='original'?routedLayer:layer([],'original'),
      visualObstacleLayer:kind==='visual'?routedLayer:layer([],'visual'),
    };
    const routedCar={x:0,y:0,heading:0};
    for(let index=0;index<12;index++)advance(routedWorld,routedCar,.25,0,0);
    assert(routedCar.x>2.9,`${kind} fallback blocked a surfaced FreeRoam route`);
  }

  const realVisualWall=collision.prepareObstacleLayer(
    triangleValues(wallTriangles),wallTriangles.map(()=>0),
    ['tunnel centre wall'],'visual',triangleValues(flatDrive),openRoute,[0],[0],
  );
  assert(collision.collisionAtVolume(realVisualWall,2,0,.18,1.18,.72),
    'a FreeRoam route incorrectly erased an unmarked structural wall');

  const unsupportedRouteWall={
    collisionObstacleLayer:collision.prepareObstacleLayer(
      triangleValues(wallTriangles),[],[],'original',[],openRoute,
    ),
    visualObstacleLayer:layer([],'visual'),
  };
  const unsupportedCar={x:0,y:0,heading:0};
  for(let index=0;index<12;index++)advance(unsupportedRouteWall,unsupportedCar,.25,0,0);
  assert(unsupportedCar.x<.2,'a FreeRoam line without ground opened a wall');

  const routeFurnitureWorld={
    collisionObstacleLayer:layer([],'original'),
    visualObstacleLayer:collision.prepareObstacleLayer(
      triangleValues(wallTriangles),wallTriangles.map(()=>0),
      ['XO_RoadBarrier temporary road furniture'],'visual',
      triangleValues(flatDrive),openRoute,[2],[0],
    ),
  };
  const routeFurnitureCar={x:0,y:0,heading:0};
  for(let index=0;index<12;index++)advance(routeFurnitureWorld,routeFurnitureCar,.25,0,0,'visual');
  assert(routeFurnitureCar.x>2.9,
    'temporary road furniture became an immovable free-roam route wall');
  const staticPropWorld={
    collisionObstacleLayer:layer([],'original'),
    visualObstacleLayer:collision.prepareObstacleLayer(
      triangleValues(wallTriangles),wallTriangles.map(()=>0),
      ['XO_FountainBase static prop'],'visual',triangleValues(flatDrive),openRoute,[2],[0],
    ),
  };
  const staticPropCar={x:0,y:0,heading:0};
  for(let index=0;index<12;index++)advance(staticPropWorld,staticPropCar,.25,0,0,'visual');
  assert(staticPropCar.x<.2,'static fountain prop was incorrectly cleared by a route line');

  const gravityDt=1/60;
  let z=10,vz=0,previous=z;
  for(let index=0;index<60;index++){
    vz-=9.81*gravityDt;
    z+=vz*gravityDt;
    assert(z<previous,'unsupported chassis failed to fall under gravity');
    previous=z;
  }
  assert(z>4.9&&z<5.1,'one second of gravity left the expected ballistic range');

  let jumpZ=0,jumpVz=6,apex=0,landed=false;
  for(let index=0;index<180;index++){
    jumpVz-=9.81*gravityDt;
    const next=jumpZ+jumpVz*gravityDt;
    if(jumpVz<=0&&next<=0){jumpZ=0;landed=true;break;}
    jumpZ=next;
    apex=Math.max(apex,jumpZ);
  }
  assert(apex>1.7&&apex<1.9,'ballistic launch did not reach its Newtonian apex');
  assert(landed&&jumpZ===0,'ballistic launch failed to return to its ground plane');
}

async function asynchronousPreparationChecks(){
  const railCap=[
    [[0,-.3,0],[0,.3,0],[0,.3,1]],
    [[0,-.3,0],[0,.3,1],[0,-.3,1]],
  ];
  const continuedRail=[
    [[0,0,0],[4,0,0],[4,0,1]],
    [[0,0,0],[4,0,1],[0,0,1]],
  ];
  const values=triangleValues([...railCap,...continuedRail]);
  const ids=[0,0,1,1],sources=['rail A end','rail B side'],roles=[1,1],semantics=[0,0];
  const synchronous=collision.prepareObstacleLayer(
    values,ids,sources,'visual',[],[],roles,semantics,
  );
  let yields=0;
  const asynchronous=await collision.prepareObstacleLayerAsync(
    values,ids,sources,'visual',[],[],roles,semantics,async()=>{yields++;},
  );
  assert(asynchronous.triangles.length===synchronous.triangles.length
    &&asynchronous.topologyFiltered===synchronous.topologyFiltered,
  'time-sliced collision preparation diverged from synchronous preparation');
  assert(yields===0,'tiny asynchronous fixture yielded unnecessarily');
}

function readWorld(htmlPath){
  const html=fs.readFileSync(htmlPath,'utf8');
  const match=html.match(/const INITIAL_WORLD=(.*);const CAR_MODEL=/s);
  if(!match)throw new Error(`${htmlPath}: embedded world payload not found`);
  assert(html.includes("?requestedCollision:'visual'"),
    `${htmlPath}: visible structural collision is not the runtime default`);
  assert(html.includes("'collision tattletale'"),
    `${htmlPath}: collision tattletale diagnostic is not embedded`);
  return JSON.parse(match[1]);
}

function readCar(htmlPath){
  const html=fs.readFileSync(htmlPath,'utf8');
  const match=html.match(/const CAR_MODEL=(.*?);<\/script>/s);
  if(!match)throw new Error(`${htmlPath}: embedded car payload not found`);
  return JSON.parse(match[1]);
}

function prepareWorld(model){
  return{
    collisionObstacleLayer:collision.prepareObstacleLayer(
      model.collisionGeometry||[],
      model.collisionSourceIds||[],
      model.collisionSources||[],
      'original',
      model.surfaces||[],
      model.routes||[],
    ),
    visualObstacleLayer:collision.prepareObstacleLayer(
      model.visualCollisionGeometry||[],
      model.visualCollisionSourceIds||[],
      model.visualCollisionSources||[],
      'visual',
      model.surfaces||[],
      model.routes||[],
      model.visualCollisionSourceRoles||[],
      model.visualCollisionSourceSemantics||[],
    ),
  };
}

function assertSourceCollidable(world,pattern,label){
  const obstacle=world.visualObstacleLayer.triangles.find(item=>
    pattern.test(item.source)&&!item.internalCap);
  assert(obstacle,`${label} has no usable vertical collision triangle`);
  const point=obstacle.points.reduce((sum,value)=>[
    sum[0]+value[0]/3,sum[1]+value[1]/3,sum[2]+value[2]/3,
  ],[0,0,0]);
  assert(collision.collisionAtVolume(world.visualObstacleLayer,point[0],point[1],
    point[2]-.2,point[2]+.2,.35),`${label} is exported but not query-collidable`);
}

function reportedObjectFamilyChecks(model,world){
  const sources=model.visualCollisionSources||[];
  const has=pattern=>sources.some(source=>pattern.test(source));
  if(model.region==='M38'){
    assert(has(/Roundfountain/i),'M38 roundabout basin is absent from visible body collision');
    assertSourceCollidable(world,/Roundfountain/i,'M38 roundabout basin');
  }
  if(model.region==='P27'){
    assert(!has(/GarbageBin/i),'P27 moveable garbage bins became permanent body collision');
  }
  if(model.region==='B26'){
    assert(has(/Pergola/i),'B26 pergola pillars are absent from visible body collision');
    assert(has(/Hedge/i),'B26 hedges are absent from visible body collision');
    assertSourceCollidable(world,/Pergola/i,'B26 pergola pillar');
    assertSourceCollidable(world,/Hedge/i,'B26 hedge');
  }
}

function prepareSurfaces(values){
  const cells=new Map(),cellSize=collision.cellSize;
  for(let triangle=0;triangle<values.length/9;triangle++){
    const at=triangle*9;
    const xs=[values[at],values[at+3],values[at+6]];
    const ys=[values[at+1],values[at+4],values[at+7]];
    const minX=Math.floor(Math.min(...xs)/cellSize),maxX=Math.floor(Math.max(...xs)/cellSize);
    const minY=Math.floor(Math.min(...ys)/cellSize),maxY=Math.floor(Math.max(...ys)/cellSize);
    for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
      const key=`${x},${y}`;
      if(!cells.has(key))cells.set(key,[]);
      cells.get(key).push(triangle);
    }
  }
  return{values,cells};
}

function surfaceHeightsAt(layer,x,y){
  const values=layer.values,cellSize=collision.cellSize;
  const candidates=layer.cells.get(`${Math.floor(x/cellSize)},${Math.floor(y/cellSize)}`)||[];
  const heights=[];
  for(const triangle of candidates){
    const at=triangle*9;
    const ax=values[at],ay=values[at+1],az=values[at+2];
    const bx=values[at+3],by=values[at+4],bz=values[at+5];
    const cx=values[at+6],cy=values[at+7],cz=values[at+8];
    const v0x=bx-ax,v0y=by-ay,v1x=cx-ax,v1y=cy-ay,v2x=x-ax,v2y=y-ay;
    const denominator=v0x*v1y-v1x*v0y;
    if(Math.abs(denominator)<1e-7)continue;
    const u=(v2x*v1y-v1x*v2y)/denominator;
    const v=(v0x*v2y-v2x*v0y)/denominator;
    const w=1-u-v;
    if(u<-.001||v<-.001||w<-.001)continue;
    const height=az*w+bz*u+cz*v;
    if(!heights.some(value=>Math.abs(value-height)<.08))heights.push(height);
  }
  return heights.sort((a,b)=>a-b);
}

function routeSegmentClear(world,surfaces,a,b,startHeight,mode='hybrid'){
  const dx=b[0]-a[0],dy=b[1]-a[1],distance=Math.hypot(dx,dy);
  if(distance<.1)return{clear:true,progress:distance,hits:0};
  const heading=Math.atan2(dy,dx),car={x:a[0],y:a[1],heading};
  let height=startHeight,hits=0;
  const contacts=new Set();
  const step=.25,count=Math.ceil(distance/step);
  for(let index=0;index<count;index++){
    const amount=Math.min(step,distance-index*step);
    const wantedX=a[0]+dx*((index+1)/count),wantedY=a[1]+dy*((index+1)/count);
    const choices=surfaceHeightsAt(surfaces,wantedX,wantedY);
    const reachable=choices
      .filter(value=>value<=height+1.5&&value>=height-2.5)
      .sort((left,right)=>right-left);
    if(reachable.length)height=reachable[0];
    const result=advance(
      world,
      car,
      Math.cos(heading)*amount,
      Math.sin(heading)*amount,
      height,
      mode,
    );
    hits+=Number(result.hit);
    if(result.contact)contacts.add(
      `${result.contact.kind}: ${result.contact.source} @ ${JSON.stringify(result.contact.point)} z ${result.contact.sliceZ}`,
    );
  }
  const progress=(car.x-a[0])*Math.cos(heading)+(car.y-a[1])*Math.sin(heading);
  return{clear:progress>distance*.9,progress,hits,distance,contacts:[...contacts].slice(0,4)};
}

function freeRoamRouteChecks(model,world){
  const surfaces=prepareSurfaces(model.surfaces||[]);
  const focus=model.start||[0,0,0];
  let checked=0,blocked=[];
  for(const route of model.routes||[]){
    for(let index=0;index+1<route.points.length;index++){
      const a=route.points[index],b=route.points[index+1];
      if(Math.hypot(a[0]-focus[0],a[1]-focus[1])>150
        ||Math.hypot(b[0]-focus[0],b[1]-focus[1])>150)continue;
      const heights=surfaceHeightsAt(surfaces,a[0],a[1]);
      if(!heights.length)continue;
      for(const [from,to,direction,fromTerminal,toTerminal] of [
        [a,b,'forward',index===0,index+2===route.points.length],
        [b,a,'reverse',index+2===route.points.length,index===0],
      ]){
        const fromHeights=surfaceHeightsAt(surfaces,from[0],from[1]);
        if(!fromHeights.length)continue;
        checked++;
        const attempts=fromHeights.map(height=>routeSegmentClear(world,surfaces,from,to,height,'visual'));
        const best=attempts.sort((left,right)=>right.progress-left.progress)[0];
        // A route endpoint may deliberately terminate at a solid fence,
        // garage or event gate. Do not reinterpret that object as an opening
        // merely because the long chassis footprint reaches past the final
        // centerline point.
        if(!best.clear&&!fromTerminal&&!(toTerminal&&best.progress>best.distance*.65))
          blocked.push({route:route.id,index,direction,a:from,b:to,...best});
      }
    }
  }
  assert(checked>=12,`${model.region}: only ${checked} nearby free-roam route segments were testable`);
  assert(blocked.length===0,
    `${model.region}: free-roam centerline blockage ${JSON.stringify(blocked.slice(0,3))}`);
  return checked;
}

function laneOffsetCensus(model,world,mode='visual',verbose=true){
  const surfaces=prepareSurfaces(model.surfaces||[]);
  const focus=model.start||[0,0,0];
  const blocked=[];
  let attempted=0,clear=0;
  for(const route of model.routes||[]){
    for(let index=0;index+1<route.points.length;index++){
      const a=route.points[index],b=route.points[index+1];
      if(Math.hypot(a[0]-focus[0],a[1]-focus[1])>150
        ||Math.hypot(b[0]-focus[0],b[1]-focus[1])>150)continue;
      const dx=b[0]-a[0],dy=b[1]-a[1],length=Math.hypot(dx,dy);
      if(length<1)continue;
      const left=[-dy/length,dx/length];
      for(const offset of [-3,-1.75,0,1.75,3]){
        const oa=[a[0]+left[0]*offset,a[1]+left[1]*offset];
        const ob=[b[0]+left[0]*offset,b[1]+left[1]*offset];
        const heights=surfaceHeightsAt(surfaces,oa[0],oa[1]);
        if(!heights.length)continue;
        attempted++;
        const attempts=heights.map(height=>routeSegmentClear(world,surfaces,oa,ob,height,mode));
        const best=attempts.sort((leftAttempt,rightAttempt)=>rightAttempt.progress-leftAttempt.progress)[0];
        if(best.clear)clear++;
        else blocked.push({route:route.id,index,offset,...best});
      }
    }
  }
  const sources=new Map();
  for(const item of blocked)for(const source of item.contacts){
    const label=source.split(' @ ')[0];
    sources.set(label,(sources.get(label)||0)+1);
  }
  const top=[...sources].sort((a,b)=>b[1]-a[1]).slice(0,12);
  if(verbose){
    console.log(`${model.region}: ${mode} lane-offset census ${clear}/${attempted} clear; ${blocked.length} blocked`);
    for(const [source,count] of top)console.log(`  ${count} blocked traces · ${source}`);
  }
  return{attempted,clear,blocked};
}

function tunnelCorridorChecks(model,world){
  const surfaces=prepareSurfaces(model.surfaces||[]),cellSize=collision.cellSize;
  let checked=0;
  const blocked=[];
  for(const route of model.routes||[])for(let index=0;index+1<route.points.length;index++){
    const a=route.points[index],b=route.points[index+1];
    const midpoint=[(a[0]+b[0])*.5,(a[1]+b[1])*.5];
    const cell=[Math.floor(midpoint[0]/cellSize),Math.floor(midpoint[1]/cellSize)];
    let nearTunnel=false;
    for(let y=-1;y<=1&&!nearTunnel;y++)for(let x=-1;x<=1&&!nearTunnel;x++){
      for(const triangle of world.visualObstacleLayer.cells.get(`${cell[0]+x},${cell[1]+y}`)||[]){
        if(/TUNNEL/i.test(world.visualObstacleLayer.triangles[triangle].source)){
          nearTunnel=true;
          break;
        }
      }
    }
    if(!nearTunnel)continue;
    const heights=surfaceHeightsAt(surfaces,a[0],a[1]);
    if(!heights.length)continue;
    checked++;
    const best=heights.map(height=>routeSegmentClear(world,surfaces,a,b,height,'visual'))
      .sort((left,right)=>right.progress-left.progress)[0];
    if(!best.clear)blocked.push({route:route.id,index,...best});
  }
  assert(checked>0,`${model.region}: no surfaced tunnel route was testable`);
  assert(blocked.length===0,
    `${model.region}: tunnel corridor became blocked ${JSON.stringify(blocked.slice(0,3))}`);
  return checked;
}

function trace(world,start,heading,distance,z,mode='hybrid'){
  const car={x:start[0],y:start[1],heading};
  let hits=0,maxStep=0;
  const step=.25,count=Math.ceil(distance/step);
  for(let index=0;index<count;index++){
    const amount=Math.min(step,distance-index*step);
    const result=advance(
      world,
      car,
      Math.cos(heading)*amount,
      Math.sin(heading)*amount,
      z,
      mode,
    );
    hits+=Number(result.hit);
    maxStep=Math.max(maxStep,result.travel);
  }
  return{
    car,
    hits,
    maxStep,
    progress:(car.x-start[0])*Math.cos(heading)+(car.y-start[1])*Math.sin(heading),
  };
}

function realWorldChecks(htmlPath){
  const model=readWorld(htmlPath);
  const carModel=readCar(htmlPath);
  const world=prepareWorld(model);
  reportedObjectFamilyChecks(model,world);
  for(const batch of model.world||[]){
    assert(batch.positions.length%9===0,
      `${model.region}: a streamed world upload splits a triangle`);
    assert(batch.positions.length===batch.normals.length
      &&batch.positions.length*2===batch.uvs.length*3,
    `${model.region}: streamed world position/normal/UV counts diverge`);
    assert(batch.positions.length/3<=32766,
      `${model.region}: a streamed world upload exceeds the triangle-safe cap`);
  }
  assert(carModel.mass===1220&&carModel.rearDrive===1,
    `${model.region}: stock 240SX mass or rear-drive split changed`);
  assert(carModel.engine.idleRpm===800&&carModel.engine.redLineRpm===6500
    &&carModel.engine.limiterRpm===7000,
  `${model.region}: stock engine limits were not exported exactly`);
  assert(Math.abs(carModel.gearbox.finalDrive-4.083)<1e-6
    &&carModel.gearbox.gears.join(',')==='3.321,1.902,1.308,1,0.9',
  `${model.region}: stock gearbox/final drive were not exported exactly`);
  assert(carModel.torqueCurve.length===9&&carModel.torqueCurve[5][1]===216,
    `${model.region}: stock torque curve was not exported`);
  assert(carModel.car.length>0&&carModel.wheel.length>0&&carModel.wheelSourceRadius>0,
    `${model.region}: body and independently transformed wheel meshes are not separate`);
  assert((model.visualCollisionSourceRoles||[]).length===(model.visualCollisionSources||[]).length,
    `${model.region}: collision role/source diagnostics are misaligned`);
  assert((model.visualCollisionSourceSemantics||[]).length===(model.visualCollisionSources||[]).length,
    `${model.region}: collision semantic/source diagnostics are misaligned`);
  assert(!(model.visualCollisionSources||[]).some(source=>
    /SPOTLIGHT|LIGHTWALL|SHOPBEAM|GLOW|FLARE|MEGALIGHT|CONSTLIGHT/i.test(source)),
  `${model.region}: a non-solid light/effect volume became body collision`);
  if(model.region==='G35')assert((model.visualCollisionSources||[]).some(source=>/TUNNEL/i.test(source)),
    'G35 tunnel walls were omitted from structural collision');
  assert((model.stats?.hiddenCollisionBarriers||0)>0,
    `${model.region}: no event/route collision barriers were filtered`);
  assert(!(model.collisionSources||[]).some(source=>{
    const match=source.match(/flags ([0-9A-F]{4})/);
    return match&&(Number.parseInt(match[1],16)&0x0200)!==0;
  }),
    `${model.region}: an event/route barrier survived the free-roam filter`);

  if(model.region==='G37'){
    const reported=trace(world,[-404.2,-68.8],-16*Math.PI/180,4,14.1,'hybrid');
    assert(reported.progress>3.5,
      `G37 reported intersection stalled after ${reported.progress.toFixed(2)} m`);
    assert(reported.maxStep<=.271,
      `G37 reported intersection gained collision energy (${reported.maxStep.toFixed(3)} m step)`);

    const originalOnly=trace(world,[-404.2,-68.8],-16*Math.PI/180,4,14.1,'original');
    const cachedDecorated={...world,parkedWorld:{collisionObstacleLayer:layer(wallTrianglesForCache())}};
    const withIgnoredCache=trace(cachedDecorated,[-404.2,-68.8],-16*Math.PI/180,4,14.1,'original');
    assert(Math.abs(originalOnly.progress-withIgnoredCache.progress)<1e-6,
      'cached GPU world altered active-world traversal');
  }

  if(model.region==='C30'){
    assert(!collision.collisionAtVolume(
      world.visualObstacleLayer,-1104.8,525.8,23.38,24.38,.72,
    ),'C30 photographed internal road seam still blocks the chassis');
  }
  if(model.region==='B25'){
    assert(world.visualObstacleLayer.topologyFiltered>0,
      'B25 has no connected guardrail end caps filtered');
    assert(!collision.collisionAtVolume(
      world.visualObstacleLayer,-1567.4,1148,52.38,53.38,.72,
    ),'B25 photographed connected guardrail cap still blocks the chassis');
  }
  if(model.region==='C22'||model.region==='C23'){
    const textureByHash=new Map((model.textures||[]).map(texture=>[texture.hash>>>0,texture.name]));
    const supportedNames=new Set((model.surfaceTextures||[])
      .map(hash=>textureByHash.get(hash>>>0)).filter(Boolean));
    assert([...supportedNames].some(name=>/BOARDWALK|BOARKWALK|PIER_PLANKS/i.test(name)),
      `${model.region}: visible marina road/deck materials still lack support`);
  }
  if(model.region==='C23')assert((model.surfaceSources||[]).some(source=>
    /ARC_UC_BASKETBALL_LV/.test(source)),
  'C23 visible basketball court still falls through to its lower collision plane');
  if(model.region==='D24'){
    assert((model.surfaceSources||[]).some(source=>
      /section 424 .*ARC_COURTGD_09/.test(source)),
    'D24 canonical garden-path terrain material ownership changed');
    assert(!(model.renderSources||[]).some(source=>
      /^Object01$/i.test(source.object)
        &&(source.materials||[]).some(material=>/PANARAMA|PANORAMA|ROADLOD|TREELINE/i.test(material.texture))),
    'D24 distant panorama/LOD aggregate returned as a local garden obstruction');
  }
  if(model.region==='M38')assert((model.visualCollisionSources||[]).some((source,index)=>
    /FOUNTAINBASE/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
  'M38 fountain base is not physical prop collision');
  if(model.region==='E24')assert((model.visualCollisionSources||[]).some((source,index)=>
    /PLANTER/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
  'E24 planters are not physical prop collision');
  if(model.region==='F38')assert((model.visualCollisionSources||[]).some((source,index)=>
    /XT_.*TREE/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
  'F38 tree trunks are not physical prop collision');
  if(model.region==='H28'){
    assert((model.surfaceSources||[]).some(source=>/XO_TrainFlatBed/i.test(source)),
      'H28 train flatbeds do not supply traversable deck support');
    assert((model.visualCollisionSources||[]).some((source,index)=>
      /XO_TrainBoxCar/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
    'H28 train vehicles are not physical body collision');
  }
  if(model.region==='H26'){
    assert((model.visualCollisionSources||[]).some((source,index)=>
      /XO_ContainerA/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
    'H26 shipping containers are not physical body collision');
    assert((model.visualCollisionSources||[]).some((source,index)=>
      /XO_ForkLiftA/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
    'H26 parked forklift is not physical body collision');
    assert((model.visualCollisionSources||[]).some((source,index)=>
      /XO_CratesA/i.test(source)&&(model.visualCollisionSourceRoles||[])[index]===2),
      'H26 solid scenery crates are not physical body collision');
  }
  if(model.region==='I29'){
    const dockSources=(model.surfaceSources||[]).filter(source=>/ARC_DOCK_CK/.test(source));
    assert(dockSources.length>0,
      'I29 visible wooden marina/dock terrain still lacks drive support');
    const dockSourceIds=new Set(dockSources.map(source=>(model.surfaceSources||[]).indexOf(source)));
    assert((model.surfaceSourceIds||[]).filter(id=>dockSourceIds.has(id)).length>150,
      'I29 exported only a fragment rather than the broad wooden dock surface');
    const dockSurfaces=prepareSurfaces(model.surfaces||[]);
    for(const point of [[60,-1290],[80,-1290],[100,-1300],[120,-1300],[150,-1300]]){
      assert(surfaceHeightsAt(dockSurfaces,...point).some(height=>Math.abs(height-13.62)<.08),
        `I29 wooden dock has a support hole at ${point.join(', ')}`);
    }
  }
  assert(!(model.visualCollisionSources||[]).some(source=>/WATER|FOAM|SPRAY|FOLIAGE|LEAVES/i.test(source)),
    `${model.region}: water or foliage became rigid body collision`);
  assert(!(model.visualCollisionSources||[]).some(source=>
    /XS sign|TrafficCone|TrashCan|GarbageBin|RoadBarrier|Barricade|ConstructionBarrier/i.test(source)),
  `${model.region}: pass-through signs or temporary road furniture became rigid collision`);
  if(model.region==='P25'){
    const texture=(model.textures||[]).find(item=>(item.hash>>>0)===0xDE762FDD);
    assert(texture?.name==='RDP_INTERSECTMIDTILE',
      'P25 DE762FDD did not resolve to the canonical intersection material');
    const rgba=Buffer.from(texture.rgba,'base64');
    let brightness=0,minimum=255,opaque=0;
    for(let index=0;index<rgba.length;index+=4){
      const value=(rgba[index]+rgba[index+1]+rgba[index+2])/3;
      brightness+=value;minimum=Math.min(minimum,value);opaque+=Number(rgba[index+3]===255);
    }
    assert(minimum>40&&brightness/(rgba.length/4)>80&&opaque===rgba.length/4,
      'P25 DE762FDD decoded as black or transparent instead of stock grey pavement');
  }

  const routeSegments=freeRoamRouteChecks(model,world);
  const tunnelSegments=model.region==='G35'?tunnelCorridorChecks(model,world):0;
  const visualLanes=laneOffsetCensus(model,world,'visual');
  assert(visualLanes.clear/visualLanes.attempted>=.95,
    `${model.region}: visible structural collision obstructs too many sampled lane offsets`);
  if(process.env.NFSU2_COLLISION_CENSUS==='1'){
    laneOffsetCensus(model,world,'hybrid');
    laneOffsetCensus(model,world,'original');
  }

  console.log(
    `${model.region}: ${model.stats.collisionGeometry.toLocaleString()} active original triangles, `+
    `${model.stats.visualCollisionGeometry.toLocaleString()} visual fallback triangles, `+
    `${model.stats.hiddenCollisionBarriers.toLocaleString()} route/event triangles filtered, `+
    `${routeSegments} nearby free-roam route segments clear`+
    (tunnelSegments?` · ${tunnelSegments} tunnel-adjacent segments clear`:''),
  );
}

function wallTrianglesForCache(){
  return[
    [[-404,-80,0],[-404,-50,0],[-404,-50,100]],
    [[-404,-80,0],[-404,-50,100],[-404,-80,100]],
  ];
}

async function main(){
  syntheticChecks();
  await asynchronousPreparationChecks();
  const files=process.argv.slice(2);
  assert(files.length>0,'usage: node scripts/pcdrive-collision-check.js <generated-runtime.html> [...]');
  for(const file of files)realWorldChecks(file);
  console.log('PC drive collision regression checks passed');
}

main().catch(error=>{console.error(error);process.exitCode=1});

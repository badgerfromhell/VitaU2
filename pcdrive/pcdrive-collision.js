'use strict';

const PcDriveCollision=(()=>{
  const cellSize=24;
  const clamp=(value,min,max)=>Math.max(min,Math.min(max,value));
  const normalize=value=>{const length=Math.hypot(...value)||1;return value.map(axis=>axis/length)};
  const cross=(a,b)=>[
    a[1]*b[2]-a[2]*b[1],
    a[2]*b[0]-a[0]*b[2],
    a[0]*b[1]-a[1]*b[0],
  ];
  const cellKey=(x,y)=>`${x},${y}`;

  function prepareDriveLayer(values){
    const cells=new Map();
    for(let triangle=0;triangle<values.length/9;triangle++){
      const at=triangle*9;
      const a=[values[at],values[at+1],values[at+2]];
      const b=[values[at+3],values[at+4],values[at+5]];
      const c=[values[at+6],values[at+7],values[at+8]];
      const normal=normalize(cross(
        [b[0]-a[0],b[1]-a[1],b[2]-a[2]],
        [c[0]-a[0],c[1]-a[1],c[2]-a[2]],
      ));
      if(Math.abs(normal[2])<.12)continue;
      const minX=Math.floor(Math.min(a[0],b[0],c[0])/cellSize);
      const maxX=Math.floor(Math.max(a[0],b[0],c[0])/cellSize);
      const minY=Math.floor(Math.min(a[1],b[1],c[1])/cellSize);
      const maxY=Math.floor(Math.max(a[1],b[1],c[1])/cellSize);
      const item={points:[a,b,c],normal};
      for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
        const key=cellKey(x,y);
        if(!cells.has(key))cells.set(key,[]);
        cells.get(key).push(item);
      }
    }
    return{cells};
  }

  function prepareRouteLayer(routes){
    const cells=new Map(),margin=1.0;
    for(const route of routes||[])for(let index=0;index+1<(route.points||[]).length;index++){
      const a=route.points[index],b=route.points[index+1];
      const segment={a,b};
      const minX=Math.floor((Math.min(a[0],b[0])-margin)/cellSize);
      const maxX=Math.floor((Math.max(a[0],b[0])+margin)/cellSize);
      const minY=Math.floor((Math.min(a[1],b[1])-margin)/cellSize);
      const maxY=Math.floor((Math.max(a[1],b[1])+margin)/cellSize);
      for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
        const key=cellKey(x,y);
        if(!cells.has(key))cells.set(key,[]);
        cells.get(key).push(segment);
      }
    }
    return{cells};
  }

  function heightOnProjectedTriangle(points,x,y){
    const [a,b,c]=points;
    const v0x=b[0]-a[0],v0y=b[1]-a[1];
    const v1x=c[0]-a[0],v1y=c[1]-a[1];
    const v2x=x-a[0],v2y=y-a[1];
    const denominator=v0x*v1y-v1x*v0y;
    if(Math.abs(denominator)<1e-7)return null;
    const u=(v2x*v1y-v1x*v2y)/denominator;
    const v=(v0x*v2y-v2x*v0y)/denominator;
    const w=1-u-v;
    if(u<-.02||v<-.02||w<-.02)return null;
    return a[2]*w+b[2]*u+c[2]*v;
  }

  function matchesDriveSurface(driveLayer,points,normal){
    if(!driveLayer)return false;
    const samples=[
      points.reduce((sum,point)=>sum.map((value,axis)=>value+point[axis]/3),[0,0,0]),
      ...points,
    ];
    for(const sample of samples){
      const candidates=driveLayer.cells.get(
        cellKey(Math.floor(sample[0]/cellSize),Math.floor(sample[1]/cellSize)),
      )||[];
      for(const candidate of candidates){
        const height=heightOnProjectedTriangle(candidate.points,sample[0],sample[1]);
        if(height===null||Math.abs(height-sample[2])>.45)continue;
        if(Math.abs(
          normal[0]*candidate.normal[0]
          +normal[1]*candidate.normal[1]
          +normal[2]*candidate.normal[2]
        )>.88)return true;
      }
    }
    return false;
  }

  function driveHeightNear(driveLayer,x,y,z){
    if(!driveLayer)return false;
    const candidates=driveLayer.cells.get(
      cellKey(Math.floor(x/cellSize),Math.floor(y/cellSize)),
    )||[];
    for(const candidate of candidates){
      const height=heightOnProjectedTriangle(candidate.points,x,y);
      // Body probes run at two chassis slices while the support sample can be
      // ahead or behind the centre on a ramp. Cover that full vertical hull,
      // including a modest uphill step, without blessing open air.
      if(height!==null&&height<=z+1.0&&height>=z-2.5)return true;
    }
    return false;
  }

  function driveHeightAcrossFace(driveLayer,x,y,z,wallX,wallY){
    if(driveHeightNear(driveLayer,x,y,z))return true;
    const length=Math.hypot(wallX,wallY);
    if(length<1e-5)return false;
    const nx=-wallY/length,ny=wallX/length;
    return driveHeightNear(driveLayer,x+nx*.58,y+ny*.58,z)
      ||driveHeightNear(driveLayer,x-nx*.58,y-ny*.58,z);
  }

  function closestDriveHeight(driveLayer,x,y,z){
    if(!driveLayer)return null;
    const candidates=driveLayer.cells.get(
      cellKey(Math.floor(x/cellSize),Math.floor(y/cellSize)),
    )||[];
    let best=null;
    for(const candidate of candidates){
      const height=heightOnProjectedTriangle(candidate.points,x,y);
      if(height===null||Math.abs(height-z)>1.55)continue;
      if(best===null||Math.abs(height-z)<Math.abs(best-z))best=height;
    }
    return best;
  }

  function internalDriveSeam(layer,obstacle,x,y,wallX,wallY,z){
    if(obstacle.kind!=='visual'||obstacle.role!==0||(obstacle.semantic&1)===0)return false;
    const length=Math.hypot(wallX,wallY);
    if(length<1e-5)return false;
    const normal=[-wallY/length,wallX/length];
    for(const distance of [.55,.9]){
      const left=closestDriveHeight(layer.driveLayer,x+normal[0]*distance,y+normal[1]*distance,z);
      const right=closestDriveHeight(layer.driveLayer,x-normal[0]*distance,y-normal[1]*distance,z);
      if(left!==null&&right!==null&&Math.abs(left-right)<=.42)return true;
    }
    return false;
  }

  function departingDriveLedge(layer,obstacle,x,y,wallX,wallY,z,motion){
    if(!motion?.grounded||!layer?.driveLayer||obstacle.role===1)return false;
    // Ordinary props never become ramps merely because they are beside a
    // road. Bit 2 is reserved for an original object whose deck is itself a
    // traversable surface (currently the repeated train flatbed family).
    if(obstacle.role===2&&(obstacle.semantic&4)===0)return false;
    const length=Math.hypot(wallX,wallY);
    if(length<1e-5)return false;
    const nx=-wallY/length,ny=wallX/length;
    const fromSide=(motion.fromX-x)*nx+(motion.fromY-y)*ny;
    const toward=(motion.dx||0)*nx+(motion.dy||0)*ny;
    if(Math.abs(fromSide)<.04||fromSide*toward>=0)return false;
    const sign=Math.sign(fromSide),near=.58;
    const inside=closestDriveHeight(layer.driveLayer,x+nx*near*sign,y+ny*near*sign,z);
    const outside=closestDriveHeight(layer.driveLayer,x-nx*near*sign,y-ny*near*sign,z);
    if(inside===null||Math.abs(inside-(motion.supportHeight??z))>.48)return false;
    if(outside!==null&&Math.abs(outside-inside)<.48)return false;
    const top=Math.max(...obstacle.points.map(point=>point[2]));
    // A ledge ends around the supporting plane. A building or tunnel wall
    // continues above it and remains solid from either direction.
    return top<=inside+.68&&top>=inside-.55;
  }

  function markConnectedRailCaps(triangles){
    const slices=triangles.map(obstacle=>{
      if(obstacle.role!==1)return null;
      const min=Math.min(...obstacle.points.map(point=>point[2]));
      const max=Math.max(...obstacle.points.map(point=>point[2]));
      const segment=triangleSlice(obstacle.points,(min+max)*.5);
      if(!segment)return null;
      return{segment,length:Math.hypot(
        segment[1][0]-segment[0][0],segment[1][1]-segment[0][1],
      ),min,max};
    });
    const endpointCell=2;
    const endpoints=new Map();
    for(let index=0;index<slices.length;index++){
      const item=slices[index];
      if(!item||item.length<2)continue;
      for(const point of item.segment){
        const key=`${Math.floor(point[0]/endpointCell)},${Math.floor(point[1]/endpointCell)}`;
        if(!endpoints.has(key))endpoints.set(key,[]);
        endpoints.get(key).push({index,point});
      }
    }
    let filtered=0;
    for(let index=0;index<triangles.length;index++){
      const cap=slices[index],obstacle=triangles[index];
      if(!cap||cap.length<.04||cap.length>1.6)continue;
      const midpoint=[
        (cap.segment[0][0]+cap.segment[1][0])*.5,
        (cap.segment[0][1]+cap.segment[1][1])*.5,
      ];
      const capDirection=[
        (cap.segment[1][0]-cap.segment[0][0])/cap.length,
        (cap.segment[1][1]-cap.segment[0][1])/cap.length,
      ];
      const nearby=[];
      const cell=[Math.floor(midpoint[0]/endpointCell),Math.floor(midpoint[1]/endpointCell)];
      for(let y=-1;y<=1;y++)for(let x=-1;x<=1;x++){
        nearby.push(...(endpoints.get(`${cell[0]+x},${cell[1]+y}`)||[]));
      }
      for(const endpoint of nearby){
        const otherIndex=endpoint.index,other=slices[otherIndex],otherObstacle=triangles[otherIndex];
        if(!other||other.length<2||otherObstacle.sourceId===obstacle.sourceId
          ||other.max<cap.min-.35||other.min>cap.max+.35)continue;
        const otherDirection=[
          (other.segment[1][0]-other.segment[0][0])/other.length,
          (other.segment[1][1]-other.segment[0][1])/other.length,
        ];
        if(Math.abs(capDirection[0]*otherDirection[0]+capDirection[1]*otherDirection[1])>.48)continue;
        if(Math.hypot(endpoint.point[0]-midpoint[0],endpoint.point[1]-midpoint[1])<1.05){
          obstacle.internalCap=true;
          filtered++;
          break;
        }
      }
    }
    return filtered;
  }

  function routesNear(routeLayer,x,y,clearance=1.0){
    if(!routeLayer)return false;
    const candidates=routeLayer.cells.get(
      cellKey(Math.floor(x/cellSize),Math.floor(y/cellSize)),
    )||[];
    for(const {a,b} of candidates){
      const dx=b[0]-a[0],dy=b[1]-a[1],length2=dx*dx+dy*dy;
      if(length2<1e-7)continue;
      const amount=clamp(((x-a[0])*dx+(y-a[1])*dy)/length2,0,1);
      if(Math.hypot(x-(a[0]+dx*amount),y-(a[1]+dy*amount))<=clearance)return true;
    }
    return false;
  }

  function conflictsWithFreeRoamRoute(routeLayer,x,y,wallX,wallY,clearance=1.0){
    if(!routeLayer)return false;
    const candidates=routeLayer.cells.get(
      cellKey(Math.floor(x/cellSize),Math.floor(y/cellSize)),
    )||[];
    for(const {a,b} of candidates){
      const dx=b[0]-a[0],dy=b[1]-a[1],length2=dx*dx+dy*dy;
      if(length2<1e-7)continue;
      const amount=clamp(((x-a[0])*dx+(y-a[1])*dy)/length2,0,1);
      if(Math.hypot(x-(a[0]+dx*amount),y-(a[1]+dy*amount))>clearance)continue;
      const wallLength=Math.hypot(wallX,wallY),routeLength=Math.sqrt(length2);
      if(wallLength<1e-7)return true;
      const alignment=Math.abs((wallX*dx+wallY*dy)/(wallLength*routeLength));
      // A face crossing the game's declared free-roam line is query/event
      // geometry, while a parallel face is a legitimate tunnel or road wall.
      if(alignment<.55)return true;
    }
    return false;
  }

  function routeClearingRoadFurniture(obstacle){
    return /ROADBARRIER|TRAFFICCONE|BARRICADE|CONSTRUCTIONBARRIER/i
      .test(obstacle.source||'');
  }

  function prepareObstacleLayer(values,sourceIds=[],sourceLabels=[],kind='unknown',driveSurfaceValues=[],routes=[],sourceRoles=[],sourceSemantics=[]){
    const cells=new Map(),triangles=[];
    const driveLayer=driveSurfaceValues.length
      ?prepareDriveLayer(driveSurfaceValues)
      :null;
    const routeLayer=routes.length
      ?prepareRouteLayer(routes)
      :null;
    for(let triangle=0;triangle<values.length/9;triangle++){
      const at=triangle*9;
      const a=[values[at],values[at+1],values[at+2]];
      const b=[values[at+3],values[at+4],values[at+5]];
      const c=[values[at+6],values[at+7],values[at+8]];
      const normal=normalize(cross(
        [b[0]-a[0],b[1]-a[1],b[2]-a[2]],
        [c[0]-a[0],c[1]-a[1],c[2]-a[2]],
      ));
      const normalZ=Math.abs(normal[2]);
      // Near-horizontal faces are ground. An inclined original polygon is
      // ground only when it agrees with named visible drive geometry; an
      // unmatched incline is an obstacle or route boundary. Treating every
      // original face above the old .55 cutoff as ground created invisible
      // ramps from coarse collision hulls such as R33 polygon 5092.
      if(kind!=='original'&&normalZ>=.55)continue;
      if(kind==='original'&&(normalZ>=.9
        ||normalZ>=.12&&matchesDriveSurface(driveLayer,[a,b,c],normal)))continue;
      const stored=triangles.length;
      triangles.push({
        points:[a,b,c],
        source:sourceLabels[sourceIds[triangle]??-1]||`${kind} triangle ${triangle}`,
        sourceId:sourceIds[triangle]??-1,
        role:kind==='original'?3:(sourceRoles[sourceIds[triangle]??-1]??0),
        semantic:kind==='original'?0:(sourceSemantics[sourceIds[triangle]??-1]??0),
        kind,
      });
      const minX=Math.floor(Math.min(a[0],b[0],c[0])/cellSize);
      const maxX=Math.floor(Math.max(a[0],b[0],c[0])/cellSize);
      const minY=Math.floor(Math.min(a[1],b[1],c[1])/cellSize);
      const maxY=Math.floor(Math.max(a[1],b[1],c[1])/cellSize);
      for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
        const key=cellKey(x,y);
        if(!cells.has(key))cells.set(key,[]);
        cells.get(key).push(stored);
      }
    }
    const topologyFiltered=kind==='visual'?markConnectedRailCaps(triangles):0;
    return{
      triangles,cells,kind,driveLayer,routeLayer,
      topologyFiltered,
      routeClearance:kind==='visual'?3.2:1.0,
    };
  }

  async function prepareDriveLayerAsync(values,yieldWork){
    const cells=new Map();
    for(let triangle=0;triangle<values.length/9;triangle++){
      const at=triangle*9;
      const a=[values[at],values[at+1],values[at+2]];
      const b=[values[at+3],values[at+4],values[at+5]];
      const c=[values[at+6],values[at+7],values[at+8]];
      const normal=normalize(cross(
        [b[0]-a[0],b[1]-a[1],b[2]-a[2]],
        [c[0]-a[0],c[1]-a[1],c[2]-a[2]],
      ));
      if(Math.abs(normal[2])>=.12){
        const minX=Math.floor(Math.min(a[0],b[0],c[0])/cellSize);
        const maxX=Math.floor(Math.max(a[0],b[0],c[0])/cellSize);
        const minY=Math.floor(Math.min(a[1],b[1],c[1])/cellSize);
        const maxY=Math.floor(Math.max(a[1],b[1],c[1])/cellSize);
        const item={points:[a,b,c],normal};
        for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
          const key=cellKey(x,y);
          if(!cells.has(key))cells.set(key,[]);
          cells.get(key).push(item);
        }
      }
      if((triangle&511)===511)await yieldWork();
    }
    return{cells};
  }

  async function prepareRouteLayerAsync(routes,yieldWork){
    const cells=new Map(),margin=1.0;
    let segments=0;
    for(const route of routes||[])for(let index=0;index+1<(route.points||[]).length;index++){
      const a=route.points[index],b=route.points[index+1],segment={a,b};
      const minX=Math.floor((Math.min(a[0],b[0])-margin)/cellSize);
      const maxX=Math.floor((Math.max(a[0],b[0])+margin)/cellSize);
      const minY=Math.floor((Math.min(a[1],b[1])-margin)/cellSize);
      const maxY=Math.floor((Math.max(a[1],b[1])+margin)/cellSize);
      for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
        const key=cellKey(x,y);
        if(!cells.has(key))cells.set(key,[]);
        cells.get(key).push(segment);
      }
      if((++segments&255)===255)await yieldWork();
    }
    return{cells};
  }

  async function markConnectedRailCapsAsync(triangles,yieldWork){
    const slices=[];
    for(let index=0;index<triangles.length;index++){
      const obstacle=triangles[index];
      if(obstacle.role!==1)slices.push(null);
      else{
        const min=Math.min(...obstacle.points.map(point=>point[2]));
        const max=Math.max(...obstacle.points.map(point=>point[2]));
        const segment=triangleSlice(obstacle.points,(min+max)*.5);
        slices.push(!segment?null:{segment,length:Math.hypot(
          segment[1][0]-segment[0][0],segment[1][1]-segment[0][1],
        ),min,max});
      }
      if((index&511)===511)await yieldWork();
    }
    const endpointCell=2,endpoints=new Map();
    for(let index=0;index<slices.length;index++){
      const item=slices[index];
      if(item&&item.length>=2)for(const point of item.segment){
        const key=`${Math.floor(point[0]/endpointCell)},${Math.floor(point[1]/endpointCell)}`;
        if(!endpoints.has(key))endpoints.set(key,[]);
        endpoints.get(key).push({index,point});
      }
      if((index&511)===511)await yieldWork();
    }
    let filtered=0;
    for(let index=0;index<triangles.length;index++){
      const cap=slices[index],obstacle=triangles[index];
      if(cap&&cap.length>=.04&&cap.length<=1.6){
        const midpoint=[(cap.segment[0][0]+cap.segment[1][0])*.5,
          (cap.segment[0][1]+cap.segment[1][1])*.5];
        const capDirection=[(cap.segment[1][0]-cap.segment[0][0])/cap.length,
          (cap.segment[1][1]-cap.segment[0][1])/cap.length];
        const nearby=[],cell=[Math.floor(midpoint[0]/endpointCell),Math.floor(midpoint[1]/endpointCell)];
        for(let y=-1;y<=1;y++)for(let x=-1;x<=1;x++)nearby.push(...(endpoints.get(`${cell[0]+x},${cell[1]+y}`)||[]));
        for(const endpoint of nearby){
          const other=slices[endpoint.index],otherObstacle=triangles[endpoint.index];
          if(!other||other.length<2||otherObstacle.sourceId===obstacle.sourceId
            ||other.max<cap.min-.35||other.min>cap.max+.35)continue;
          const otherDirection=[(other.segment[1][0]-other.segment[0][0])/other.length,
            (other.segment[1][1]-other.segment[0][1])/other.length];
          if(Math.abs(capDirection[0]*otherDirection[0]+capDirection[1]*otherDirection[1])>.48)continue;
          if(Math.hypot(endpoint.point[0]-midpoint[0],endpoint.point[1]-midpoint[1])<1.05){obstacle.internalCap=true;filtered++;break}
        }
      }
      if((index&511)===511)await yieldWork();
    }
    return filtered;
  }

  async function prepareObstacleLayerAsync(values,sourceIds=[],sourceLabels=[],kind='unknown',driveSurfaceValues=[],routes=[],sourceRoles=[],sourceSemantics=[],yieldWork=async()=>{}){
    const cells=new Map(),triangles=[];
    const driveLayer=driveSurfaceValues.length
      ?await prepareDriveLayerAsync(driveSurfaceValues,yieldWork):null;
    const routeLayer=routes.length
      ?await prepareRouteLayerAsync(routes,yieldWork):null;
    for(let triangle=0;triangle<values.length/9;triangle++){
      const at=triangle*9,a=[values[at],values[at+1],values[at+2]],
        b=[values[at+3],values[at+4],values[at+5]],c=[values[at+6],values[at+7],values[at+8]];
      const normal=normalize(cross([b[0]-a[0],b[1]-a[1],b[2]-a[2]],
        [c[0]-a[0],c[1]-a[1],c[2]-a[2]]));
      const normalZ=Math.abs(normal[2]);
      if((kind!=='original'&&normalZ<.55)
        ||(kind==='original'&&normalZ<.9
          &&!(normalZ>=.12&&matchesDriveSurface(driveLayer,[a,b,c],normal)))){
        const stored=triangles.length;
        triangles.push({points:[a,b,c],
          source:sourceLabels[sourceIds[triangle]??-1]||`${kind} triangle ${triangle}`,
          sourceId:sourceIds[triangle]??-1,
          role:kind==='original'?3:(sourceRoles[sourceIds[triangle]??-1]??0),
          semantic:kind==='original'?0:(sourceSemantics[sourceIds[triangle]??-1]??0),kind});
        const minX=Math.floor(Math.min(a[0],b[0],c[0])/cellSize),maxX=Math.floor(Math.max(a[0],b[0],c[0])/cellSize),
          minY=Math.floor(Math.min(a[1],b[1],c[1])/cellSize),maxY=Math.floor(Math.max(a[1],b[1],c[1])/cellSize);
        for(let y=minY;y<=maxY;y++)for(let x=minX;x<=maxX;x++){
          const key=cellKey(x,y);if(!cells.has(key))cells.set(key,[]);cells.get(key).push(stored);
        }
      }
      if((triangle&511)===511)await yieldWork();
    }
    const topologyFiltered=kind==='visual'
      ?await markConnectedRailCapsAsync(triangles,yieldWork):0;
    return{triangles,cells,kind,driveLayer,routeLayer,topologyFiltered,
      routeClearance:kind==='visual'?3.2:1.0};
  }

  function triangleSlice(triangle,z){
    const points=[];
    for(let edge=0;edge<3;edge++){
      const a=triangle[edge],b=triangle[(edge+1)%3];
      const da=a[2]-z,db=b[2]-z;
      if(Math.abs(da)<1e-5)points.push([a[0],a[1]]);
      if(da*db<0){
        const amount=da/(da-db);
        points.push([
          a[0]+(b[0]-a[0])*amount,
          a[1]+(b[1]-a[1])*amount,
        ]);
      }
    }
    const unique=[];
    for(const point of points){
      if(!unique.some(other=>Math.hypot(point[0]-other[0],point[1]-other[1])<1e-4)){
        unique.push(point);
      }
    }
    return unique.length>=2?[unique[0],unique[1]]:null;
  }

  function collisionAtVolume(layer,x,y,zMin,zMax,radius,motion=null){
    const candidates=new Set();
    const minX=Math.floor((x-radius)/cellSize),maxX=Math.floor((x+radius)/cellSize);
    const minY=Math.floor((y-radius)/cellSize),maxY=Math.floor((y+radius)/cellSize);
    for(let cy=minY;cy<=maxY;cy++)for(let cx=minX;cx<=maxX;cx++){
      for(const triangle of layer?.cells.get(cellKey(cx,cy))||[])candidates.add(triangle);
    }
    let best=null;
    for(const index of candidates){
      const obstacle=layer.triangles[index];
      if(obstacle.internalCap)continue;
      const triangleMin=Math.min(...obstacle.points.map(point=>point[2]));
      const triangleMax=Math.max(...obstacle.points.map(point=>point[2]));
      if(triangleMax<zMin||triangleMin>zMax)continue;
      const span=triangleMax-triangleMin;
      const low=Math.max(zMin,triangleMin),high=Math.min(zMax,triangleMax);
      const sliceHeights=span>1e-6&&high-low>1e-6
        ?[low+(high-low)*.08,(low+high)*.5,low+(high-low)*.92]
        :[(low+high)*.5];
      for(const sliceZ of sliceHeights){
        const segment=triangleSlice(obstacle.points,sliceZ);
        if(!segment)continue;
        const [a,b]=segment,abx=b[0]-a[0],aby=b[1]-a[1];
        const length2=abx*abx+aby*aby;
        if(length2<1e-7)continue;
        const amount=clamp(((x-a[0])*abx+(y-a[1])*aby)/length2,0,1);
        const qx=a[0]+abx*amount,qy=a[1]+aby*amount;
        const dx=x-qx,dy=y-qy,distance=Math.hypot(dx,dy);
        if(distance>=radius)continue;
        if(internalDriveSeam(layer,obstacle,qx,qy,abx,aby,sliceZ))continue;
        if(departingDriveLedge(layer,obstacle,qx,qy,abx,aby,sliceZ,motion))continue;
        // RoutesFreeRoam is the game's own statement that this is an open
        // driving line. Crossing faces may be query/event geometry, while
        // parallel faces remain legitimate tunnel walls and roadside rails.
        const clearingFurniture=routeClearingRoadFurniture(obstacle);
        const onRouteCenter=routesNear(layer.routeLayer,qx,qy,.9);
        const routeConflict=(clearingFurniture
          ?routesNear(layer.routeLayer,qx,qy,layer.routeClearance)
          :onRouteCenter||conflictsWithFreeRoamRoute(
            layer.routeLayer,qx,qy,abx,aby,layer.routeClearance))
          &&driveHeightAcrossFace(layer.driveLayer,qx,qy,sliceZ,abx,aby);
        const routeOpeningCandidate=(obstacle.semantic&8)!==0;
        const routeConditionalFurniture=(obstacle.semantic&16)!==0;
        const driveableDeck=(obstacle.semantic&4)!==0;
        // Rails and fences that cut directly across a declared route are gate
        // or chunk-edge faces. Parallel rails remain solid, and an unmarked
        // structural wall is never erased merely because a route is nearby.
        const routeCrossingRail=obstacle.role===1&&onRouteCenter
          &&conflictsWithFreeRoamRoute(
            layer.routeLayer,qx,qy,abx,aby,layer.routeClearance);
        if(routeConflict&&(obstacle.kind==='original'||clearingFurniture
          ||routeOpeningCandidate||routeConditionalFurniture
          ||driveableDeck||routeCrossingRail))continue;
        const normal=distance>1e-5?[dx/distance,dy/distance]:normalize([-aby,abx]);
        const penetration=radius-distance;
        if(!best||penetration>best.penetration){
          best={normal,penetration,source:obstacle.source,sourceId:obstacle.sourceId,role:obstacle.role,kind:obstacle.kind,index,point:[qx,qy],sliceZ};
        }
      }
    }
    return best;
  }

  function collisionAt(layer,x,y,z,radius){
    return collisionAtVolume(layer,x,y,z,z,radius);
  }

  function collisionAtWorld(world,x,y,z,radius,mode='hybrid'){
    if(mode==='off')return null;
    const original=mode!=='visual'
      ?collisionAt(world?.collisionObstacleLayer,x,y,z,radius)
      :null;
    if(original||mode==='original')return original;
    return collisionAt(world?.visualObstacleLayer,x,y,z,radius);
  }

  function collisionVolumeAtWorld(world,x,y,zMin,zMax,radius,mode='hybrid',motion=null){
    if(mode==='off')return null;
    const original=mode!=='visual'
      ?collisionAtVolume(world?.collisionObstacleLayer,x,y,zMin,zMax,radius,motion)
      :null;
    if(original||mode==='original')return original;
    return collisionAtVolume(world?.visualObstacleLayer,x,y,zMin,zMax,radius,motion);
  }

  function resolveBodyMotion(car,dx,dy,z,world,mode='hybrid',context={}){
    let x=car.x,y=car.y,hit=false,lastContact=null;
    const requestedTravel=Math.hypot(dx,dy);
    const body=context.body||[4.52,1.69,1.29];
    // Cover the actual body width and use enough longitudinal samples that
    // an angled corner cannot enter a wall through a gap between circles.
    // The former .43-width, three-circle approximation ended inside the tyre
    // track and was especially weak while grinding a wall.
    const radius=clamp(body[1]*.46,.68,.86);
    const centerOffset=Math.max(.7,body[0]*.5-radius);
    const offsets=[-centerOffset,-centerOffset*.5,0,centerOffset*.5,centerOffset];
    // Sweep long steps in bounded pieces. Ordinary 240 Hz motion normally
    // needs one piece; impacts, stalls and low frame-rate catch-up cannot jump
    // a thin fence or wall between the old and new positions.
    const sweepCount=Math.max(1,Math.ceil(requestedTravel/Math.max(.16,radius*.3)));
    const stepDx=dx/sweepCount,stepDy=dy/sweepCount;
    for(let sweep=0;sweep<sweepCount;sweep++){
      const originX=x,originY=y;
      let moveX=stepDx,moveY=stepDy;
      x=originX+moveX;
      y=originY+moveY;
      for(let pass=0;pass<5;pass++){
        let contact=null;
        const headingCos=Math.cos(car.heading),headingSin=Math.sin(car.heading);
        for(const offset of offsets){
          const px=x+headingCos*offset,py=y+headingSin*offset;
          const candidate=collisionVolumeAtWorld(world,px,py,z+.15,
            z+Math.max(1.2,Math.min(1.35,body[2])),radius,mode,{
              grounded:Boolean(context.grounded),supportHeight:context.supportHeight??z,
              // Ledge sidedness belongs to the chassis trajectory. A front
              // hull sample may already straddle an edge while the car is
              // legitimately departing the supported platform.
              fromX:originX,fromY:originY,
              dx:moveX,dy:moveY,
            });
          if(candidate&&(!contact||candidate.penetration>contact.penetration))contact=candidate;
        }
        if(!contact)break;
        hit=true;
        lastContact=contact;
        const inward=moveX*contact.normal[0]+moveY*contact.normal[1];
        if(inward<0){
          moveX-=contact.normal[0]*inward;
          moveY-=contact.normal[1]*inward;
        }
        x=originX+moveX+contact.normal[0]*(contact.penetration+.008);
        y=originY+moveY+contact.normal[1]*(contact.penetration+.008);
      }
    }
    // A collision may remove energy, but it must never create a multi-metre
    // launch when several faces overlap or a streamed world arrives around the car.
    const resultingX=x-car.x,resultingY=y-car.y;
    const resultingTravel=Math.hypot(resultingX,resultingY);
    const maximumTravel=Math.max(requestedTravel+.02,.12);
    if(resultingTravel>maximumTravel){
      const amount=maximumTravel/resultingTravel;
      x=car.x+resultingX*amount;
      y=car.y+resultingY*amount;
    }
    return{x,y,hit,contact:lastContact,travel:Math.hypot(x-car.x,y-car.y)};
  }

  function debugGeometry(layer,bucketCount=12){
    const buckets=Array.from({length:bucketCount},()=>[]);
    for(let index=0;index<(layer?.triangles.length||0);index++){
      const obstacle=layer.triangles[index];
      if(obstacle.internalCap)continue;
      const bucket=Math.abs(obstacle.sourceId>=0?obstacle.sourceId:index)%bucketCount;
      for(const point of obstacle.points)buckets[bucket].push(...point);
    }
    return buckets;
  }

  function debugGeometryByRole(layer,bucketCount=12){
    const roles=Array.from({length:4},()=>Array.from({length:bucketCount},()=>[]));
    for(let index=0;index<(layer?.triangles.length||0);index++){
      const obstacle=layer.triangles[index];
      if(obstacle.internalCap)continue;
      const role=clamp(obstacle.role??0,0,3);
      const bucket=Math.abs(obstacle.sourceId>=0?obstacle.sourceId:index)%bucketCount;
      for(const point of obstacle.points)roles[role][bucket].push(...point);
    }
    return roles;
  }

  return{
    cellSize,
    prepareObstacleLayer,
    prepareObstacleLayerAsync,
    triangleSlice,
    collisionAt,
    collisionAtVolume,
    collisionAtWorld,
    collisionVolumeAtWorld,
    resolveBodyMotion,
    debugGeometry,
    debugGeometryByRole,
  };
})();

if(typeof module!=='undefined'&&module.exports)module.exports=PcDriveCollision;

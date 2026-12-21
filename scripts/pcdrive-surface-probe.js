'use strict';

const fs=require('fs');

const [file,xText,yText,radiusText='0',stepText='2']=process.argv.slice(2);
if(!file||xText===undefined||yText===undefined){
  throw new Error('usage: node scripts/pcdrive-surface-probe.js <runtime.html> <x> <y>');
}

const x=Number(xText),y=Number(yText),radius=Number(radiusText),step=Number(stepText);
if(!Number.isFinite(x)||!Number.isFinite(y))throw new Error('x and y must be finite numbers');
if(!Number.isFinite(radius)||radius<0||!Number.isFinite(step)||step<=0)throw new Error('radius and step must be positive numbers');

const html=fs.readFileSync(file,'utf8');
const start=html.indexOf('const INITIAL_WORLD=');
const end=html.indexOf(';const CAR_MODEL=',start);
if(start<0||end<0)throw new Error(`${file}: embedded world payload not found`);
const model=JSON.parse(html.slice(start+'const INITIAL_WORLD='.length,end));

function heightAt(values,at){
  const ax=values[at],ay=values[at+1],az=values[at+2];
  const bx=values[at+3],by=values[at+4],bz=values[at+5];
  const cx=values[at+6],cy=values[at+7],cz=values[at+8];
  const denominator=(by-cy)*(ax-cx)+(cx-bx)*(ay-cy);
  if(Math.abs(denominator)<1e-7)return null;
  const u=((by-cy)*(x-cx)+(cx-bx)*(y-cy))/denominator;
  const v=((cy-ay)*(x-cx)+(ax-cx)*(y-cy))/denominator;
  const w=1-u-v;
  if(u<-.0001||v<-.0001||w<-.0001)return null;
  return u*az+v*bz+w*cz;
}

function probe(label,values,sourceIds=[],sourceLabels=[],textures=[]){
  const hits=[];
  for(let at=0;at<values.length;at+=9){
    const height=heightAt(values,at);
    if(height===null)continue;
    const triangle=at/9,sourceId=sourceIds[triangle]??-1;
    hits.push({height,texture:textures[triangle]??0,source:sourceLabels[sourceId]||''});
  }
  hits.sort((a,b)=>b.height-a.height);
  console.log(`${label}: ${hits.length} layers`);
  for(const hit of hits.slice(0,24)){
    console.log(`  z ${hit.height.toFixed(4)} · tex ${(hit.texture>>>0).toString(16).toUpperCase().padStart(8,'0')}${hit.source?' · '+hit.source:''}`);
  }
}

probe('visual drive',model.surfaces||[],model.surfaceSourceIds||[],model.surfaceSources||[],model.surfaceTextures||[]);
probe('original collision support',model.collisionSurfaces||[]);

if(radius>0){
  function topAt(values,px,py){
    let top=null;
    for(let at=0;at<values.length;at+=9){
      const ax=values[at],ay=values[at+1],az=values[at+2];
      const bx=values[at+3],by=values[at+4],bz=values[at+5];
      const cx=values[at+6],cy=values[at+7],cz=values[at+8];
      const denominator=(by-cy)*(ax-cx)+(cx-bx)*(ay-cy);
      if(Math.abs(denominator)<1e-7)continue;
      const u=((by-cy)*(px-cx)+(cx-bx)*(py-cy))/denominator;
      const v=((cy-ay)*(px-cx)+(ax-cx)*(py-cy))/denominator;
      const w=1-u-v;
      if(u<-.0001||v<-.0001||w<-.0001)continue;
      const height=u*az+v*bz+w*cz;
      if(top===null||height>top)top=height;
    }
    return top;
  }
  console.log(`coverage grid: radius ${radius}, step ${step}; V=visual, C=collision-only, .=hole`);
  for(let dy=radius;dy>=-radius-.001;dy-=step){
    let row='';
    for(let dx=-radius;dx<=radius+.001;dx+=step){
      const visual=topAt(model.surfaces||[],x+dx,y+dy);
      const collision=topAt(model.collisionSurfaces||[],x+dx,y+dy);
      row+=visual!==null?'V':collision!==null?'C':'.';
    }
    console.log(row);
  }
}

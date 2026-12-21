'use strict';

const fs=require('fs');

const [file,filterText='']=process.argv.slice(2);
if(!file)throw new Error('usage: node scripts/pcdrive-source-census.js <runtime.html> [filter]');
const html=fs.readFileSync(file,'utf8');
const start=html.indexOf('const INITIAL_WORLD=');
const end=html.indexOf(';const CAR_MODEL=',start);
if(start<0||end<0)throw new Error(`${file}: embedded world payload not found`);
const model=JSON.parse(html.slice(start+'const INITIAL_WORLD='.length,end));
const filter=filterText.toUpperCase();

function census(label,sources,ids,roles=[]){
  const counts=new Map();
  for(const id of ids||[])counts.set(id,(counts.get(id)||0)+1);
  const rows=(sources||[]).map((source,id)=>({
    source,id,role:roles[id]??0,triangles:counts.get(id)||0,
  })).filter(row=>!filter||row.source.toUpperCase().includes(filter));
  rows.sort((a,b)=>b.triangles-a.triangles||a.source.localeCompare(b.source));
  console.log(`${label}: ${rows.length} matching sources`);
  for(const row of rows)console.log(`  ${String(row.triangles).padStart(6)} tris · role ${row.role} · ${row.source}`);
}

census('drive support',model.surfaceSources,model.surfaceSourceIds);
census('original collision',model.collisionSources,model.collisionSourceIds);
census('visual collision',model.visualCollisionSources,model.visualCollisionSourceIds,
  model.visualCollisionSourceRoles);

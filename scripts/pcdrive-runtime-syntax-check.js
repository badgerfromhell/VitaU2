'use strict';

const fs=require('fs');
const vm=require('vm');

const files=process.argv.slice(2);
if(!files.length)throw new Error('usage: node scripts/pcdrive-runtime-syntax-check.js <generated-runtime.html> [...]');

for(const file of files){
  const html=fs.readFileSync(file,'utf8');
  const scripts=[...html.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/gi)].map(match=>match[1]);
  if(scripts.length<4)throw new Error(`${file}: expected embedded config, collision, handling, and runtime scripts`);
  new vm.Script(scripts.join('\n'),{filename:file});
  console.log(`${file}: ${scripts.length} embedded scripts compile`);
}

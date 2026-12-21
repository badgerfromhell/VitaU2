'use strict';

const fs=require('fs');

const file=process.argv[2];
if(!file)throw new Error('usage: node scripts/pcdrive-runtime-feature-check.js <generated-runtime.html>');
const html=fs.readFileSync(file,'utf8');
function assert(condition,message){if(!condition)throw new Error(message)}

for(const key of ['grip','frontGrip','rearGrip','cornering','frontResponse','alignment',
  'relaxation','lowSpeedHold','yawRecovery','steering','steeringSlew',
  'acceleration','gravity','mass','frontSpring','rearSpring',
  'frontDamping','rearDamping','yawInertia','pitchResponse','rollResponse',
  'pitchDamping','rollDamping','rollCoupling']){
  assert(html.includes(`['${key}'`),`live tuning control ${key} is missing`);
}
assert(html.includes('id="tune-stable">Stable chassis</button>')
  &&html.includes('rollResponse:.725')&&html.includes('pitchDamping:1.8')
  &&html.includes('rollDamping:2.675')&&html.includes('rollCoupling:2.5'),
  'the confirmed stable chassis tune is not available as a preset');
assert(html.includes('id="tune-front-track">Front-track test</button>')
  &&html.includes('frontResponse:1.35')&&html.includes('alignment:1.35'),
  'front-wheel tracking experiment is not available as a reversible preset');
assert(html.includes('fetchRegionJson(record)')&&html.includes('new Worker(')
  &&html.includes('new Float32Array(value||[])'),
'region payloads are not decoded and transferred by the background worker');
assert(html.includes('new URL(`/region/${record}`,location.href).href')
  &&html.includes('postMessage({id,url})'),
  'blob worker region requests are not supplied an absolute page-based URL');
assert(html.includes('disableRegionWorker(error.message);return fetchJson(url)'),
  'worker loading failure does not fall back to a direct same-origin fetch');
assert(html.includes("try{localStorage.setItem(tuningStorageKey,JSON.stringify(tuning))}catch(_error){}"),
  'optional browser tuning storage can still abort runtime startup');
assert(html.includes('stagedWorld')&&html.includes('predictedRegion()'),
  'look-ahead region staging is missing');
assert(html.includes('pendingRecord!==current.record'),
  'an irrelevant speculative request can delay an actual region crossing');
assert(html.includes('yieldPreparation(budget)')&&html.includes('prepareObstacleLayerAsync'),
  'main-thread scene preparation is not time-sliced');
assert(html.includes('collisionDebug={original:null,visual:null}'),
  'collision debug geometry is still eagerly built during region streaming');
assert(html.includes('tyre limit ${limitedTyres}/4'),
  'tyre saturation telemetry is missing');
assert(html.includes('PcDriveHandling.suspensionStep')&&html.includes('normalLoad:'),
  'wheel suspension loads are not connected to the tyre model');
assert(html.includes('PcDriveHandling.wheelReferencePoints')
  &&html.includes('const fixedPhysicsStep=1/240'),
  'rendering and fixed-step slope physics do not share canonical wheel references');
assert(html.includes('model.asset.cull=true')
  &&html.includes('if(asset.cull){gl.enable(gl.CULL_FACE)'),
  'world back-face culling is missing, allowing terrain-shell backsides to cover the scene');
assert(html.includes("asset.cull&&mode!=='cutout'")
  &&html.includes('setBatchCulling(asset,mode)'),
  'cutout foliage cards are still being culled like solid terrain');
assert(html.includes('bodyGeometryBounds')&&html.includes('drawCarMapping()')
  &&html.includes('renderSourceAlongRay(activeWorld,eye,target)'),
  'car geometry or aimed world-source diagnostics are missing');
assert(html.includes('function drawCarForces()')&&html.includes('function drawArrow(')
  &&html.includes('white front-wheel direction')&&html.includes('cyan direction of motion'),
  'simultaneous motion, tyre, engine, gravity, and suspension force arrows are missing');
assert(html.includes('PcDriveHandling.automaticDriveControls')
  &&html.includes('serviceBrake:controls.serviceBrake')
  &&html.includes('handbrake:controls.handbrake'),
  'brake/reverse state machine or rear handbrake is not connected to the runtime');
assert(html.includes('navigator.getGamepads')&&html.includes('pad.buttons?.[7]')
  &&html.includes('pad.buttons?.[6]')&&html.includes('pad.buttons?.[0]'),
  'gamepad steering, triggers, or A/Cross handbrake mapping is missing');
assert(html.includes("mode:'chassis'")&&html.includes("camera.mode==='chassis'?'motion':'chassis'")
  &&html.includes('function chaseHeading(dt)')&&html.includes('Math.PI/6'),
  'bounded direction-of-motion chase camera is missing');
assert(html.includes('supportHeight:support?.height??z,body:carModel.body'),
  'body collision is not using the decoded car dimensions');
assert(html.includes('spawnClearanceAt')&&html.includes('overhead.height>height+.42'),
  'spawn selection can still place the chassis under an overhead drive deck');
assert(html.includes('enforceChassisFloor')
  &&html.includes('PcDriveHandling.chassisContactPoints')
  &&html.includes('PcDriveHandling.resolveChassisGroundContact'),
  'the mass/inertia chassis-ground contact is missing');
assert(html.includes('mirroredWheelBatches')&&html.includes('mirroredWheelAsset')
  &&html.includes("carModel.wheelContacts[index][1]>0?mirroredWheelAsset:wheelAsset")
  &&html.includes("spin=(car.wheelRotations?.[index]||0)*(mount[1]>0?-1:1)"),
  'side-specific wheel geometry, winding, normals, or spin are missing');
assert(html.includes('supportPose=resolveBodyMotion')
  &&html.includes('compressionRate'),
  'terrain is not sampled at the collision-resolved pose or relative damper motion is missing');
assert(html.includes('selectStableSurfaceContact')&&html.includes('contactTrace')
  &&html.includes('candidate.normal[2]<.45')&&html.includes("Math.min(.025"),
  'contact continuity, anomaly tracing, or bounded normal correction is missing');
assert(html.includes('id="drive-hud"')&&html.includes('speedValue.textContent')
  &&html.includes('gearValue.textContent')&&html.includes('rpmValue.textContent'),
  'lower-left speed, gear, and RPM telemetry is missing');
assert(html.includes('routeResetPose')&&html.includes('rememberSafeReset')
  &&html.includes('safeResetPose?routeResetPose'),
  'reset still teleports only to a fixed region start instead of a safe route point');

console.log(`${file}: handling controls and staged background streaming features present`);

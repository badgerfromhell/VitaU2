'use strict';

const path=require('path');
const handling=require(path.join(__dirname,'..','static','pcdrive-handling.js'));

function assert(condition,message){
  if(!condition)throw new Error(message);
}

const options={
  mass:1220,
  body:[4.52,1.69,1.29],
  rearDrive:1,
  steerRatio:1.1,
  engine:{idleRpm:800,redLineRpm:6500,limiterRpm:7000},
  gearbox:{finalDrive:4.083,reverse:-3.657,gears:[3.321,1.902,1.308,1,.9]},
  torqueCurve:[[800,140],[1575,150],[2350,160],[3125,180],[3900,200],
    [4675,216],[5450,203],[6225,170],[7000,150]],
  wheelContacts:[[1.39,.821],[1.39,-.821],[-1.049,-.801],[-1.049,.801]],
  tyreWidths:[.205,.205,.205,.205],
};
const allWheels=options.wheelContacts.map(()=>({grounded:true}));

function run(state,seconds,input={},overrides={}){
  const dt=1/120;
  for(let elapsed=0;elapsed<seconds;elapsed+=dt){
    state={...state,...handling.step(state,{
      steer:0,throttle:0,reverse:false,braking:false,highSpeed:false,
      grounded:true,supportedWheels:4,wheels:allWheels,...input,
    },dt,{...options,...overrides})};
  }
  return state;
}

const atRest={heading:0,longitudinalSpeed:0,lateralSpeed:0,yawRate:0,slipAngle:0};
const acceleration=run({...atRest},2,{throttle:1});
assert(acceleration.longitudinalSpeed>8,'rear-wheel drive did not accelerate the car');
assert(acceleration.wheelStates.slice(0,2).every(wheel=>!wheel.driven),
  '240SX front wheels incorrectly received drive torque');
assert(acceleration.wheelStates.slice(2).every(wheel=>wheel.driven&&wheel.forceX>0),
  '240SX rear wheels did not receive drive torque');
assert(acceleration.engineRpm>=800&&acceleration.engineRpm<=7000,
  'stock engine escaped its decoded rpm range');
assert(acceleration.gear>=1&&acceleration.gear<=5,
  'automatic gearbox selected an invalid stock gear');

const straight=run({...atRest,longitudinalSpeed:30},3,{throttle:1});
assert(Math.abs(straight.heading)<1e-9,'straight travel accumulated yaw');
assert(Math.abs(straight.lateralSpeed)<1e-9,'straight travel accumulated lateral drift');

const turning=run({...atRest,longitudinalSpeed:18},.75,{steer:.45,throttle:1});
assert(turning.heading>.08,'front-wheel steering produced insufficient yaw');
assert(turning.wheelStates.slice(0,2).every(wheel=>wheel.steerAngle>0),
  'front wheels did not receive steering angle');
assert(turning.wheelStates[0].steerAngle>turning.wheelStates[1].steerAngle,
  'front wheels do not use inside/outside Ackermann angles');
assert(turning.wheelStates.slice(2).every(wheel=>wheel.steerAngle===0),
  'rear wheels incorrectly steered');
assert(Number.isFinite(turning.slipAngle)&&Math.abs(turning.slipAngle)<1.2,
  'four-wheel tyre integration became unstable');

const reverse=run({...atRest,longitudinalSpeed:-6},.75,{steer:.5,reverse:true});
assert(reverse.heading<-.04,'reverse steering did not invert yaw direction');

const partial=handling.step({...atRest,longitudinalSpeed:12},{
  throttle:1,steer:.2,grounded:true,supportedWheels:2,
  wheels:[{grounded:true},{grounded:false},{grounded:true},{grounded:false}],
},1/60,options);
assert(partial.wheelStates.filter(wheel=>wheel.grounded).length===2,
  'individual wheel support was collapsed into one chassis contact');
assert(partial.wheelStates[1].forceX===0&&partial.wheelStates[1].forceY===0,
  'unsupported wheel generated tyre force');

const sliding={...atRest,longitudinalSpeed:18,lateralSpeed:3,yawRate:.4};
const coastGrip=run({...sliding},.2,{throttle:0,steer:.3});
const powerGrip=run({...sliding},.2,{throttle:1,steer:.3});
assert(Math.abs(powerGrip.wheelStates[2].forceY)<Math.abs(coastGrip.wheelStates[2].forceY)
  &&powerGrip.wheelStates[2].forceX>0,
  'rear drive torque did not consume rear-tyre lateral grip');
const recovered=run(sliding,2,{steer:0,throttle:0});
assert(Math.abs(recovered.lateralSpeed)<.05&&Math.abs(recovered.yawRate)<.02,
  'released tyres did not recover from a slide');

const walking=run({...atRest,longitudinalSpeed:.75,lateralSpeed:.35,yawRate:.2},1,
  {steer:0,throttle:0});
assert(Math.abs(walking.lateralSpeed)<.03&&Math.abs(walking.yawRate)<.03,
  'low-speed static grip left the chassis skating sideways');
const firstSteer=handling.step({...atRest,longitudinalSpeed:12},{
  throttle:0,steer:1,grounded:true,supportedWheels:4,wheels:allWheels,
},1/120,options);
assert(firstSteer.steeringInput>0&&firstSteer.steeringInput<.05,
  'steering input snapped instead of slewing');

const mildSlip={...atRest,longitudinalSpeed:18,lateralSpeed:.35,
  wheelForceY:[0,0,0,0]};
const stockFront=handling.step(mildSlip,{
  throttle:0,steer:.12,grounded:true,supportedWheels:4,wheels:allWheels,
},1/120,{...options,tuning:{frontResponse:1,alignment:.25}});
const trackingFront=handling.step(mildSlip,{
  throttle:0,steer:.12,grounded:true,supportedWheels:4,wheels:allWheels,
},1/120,{...options,tuning:{frontResponse:1.5,alignment:2}});
assert(trackingFront.wheelStates.slice(0,2).reduce((sum,wheel)=>sum+Math.abs(wheel.forceY),0)
  >stockFront.wheelStates.slice(0,2).reduce((sum,wheel)=>sum+Math.abs(wheel.forceY),0),
  'front response and velocity alignment do not increase front-axle authority');

const serviceBraked=handling.step({...atRest,longitudinalSpeed:12},{
  throttle:0,serviceBrake:1,grounded:true,supportedWheels:4,wheels:allWheels,
},1/60,options);
assert(serviceBraked.longitudinalSpeed<12&&serviceBraked.serviceBrake===1,
  'service brake did not slow all supported wheels');
const handbraked=handling.step({...atRest,longitudinalSpeed:12,
  wheelRotations:[1,1,1,1]}, {
  throttle:0,handbrake:1,grounded:true,supportedWheels:4,wheels:allWheels,
},1/60,options);
assert(handbraked.wheelRotations[0]>1&&handbraked.wheelRotations[1]>1
  &&handbraked.wheelRotations[2]===1&&handbraked.wheelRotations[3]===1,
  'handbrake did not lock only the rear wheel rotations');
assert(handbraked.wheelStates.slice(2).every(wheel=>wheel.forceX<0)
  &&handbraked.wheelStates.slice(0,2).every(wheel=>wheel.forceX===0),
  'handbrake force was not confined to the rear axle');

const forwardBrake=handling.automaticDriveControls(
  {longitudinalSpeed:10,gear:2},{back:1},1/60);
assert(forwardBrake.serviceBrake===1&&!forwardBrake.reverse&&forwardBrake.throttle===0,
  'S/left-trigger engaged reverse while the car was still moving forward');
let automatic={longitudinalSpeed:0,gear:1,reverseMode:false,reverseHold:0};
for(let index=0;index<8;index++){
  const controls=handling.automaticDriveControls(automatic,{back:1},1/60);
  automatic={...automatic,...controls};
}
assert(automatic.reverseMode&&automatic.reverse&&automatic.throttle===1,
  'holding brake at rest did not select automatic reverse');
const reverseRelease=handling.automaticDriveControls(
  {...automatic,longitudinalSpeed:-5,gear:-1},{},1/60);
assert(reverseRelease.reverse&&reverseRelease.throttle===0
  &&reverseRelease.serviceBrake===1,
  'releasing reverse did not automatically brake the backwards roll');
const reverseCoast=handling.step({...atRest,longitudinalSpeed:-5},{
  throttle:0,reverse:true,serviceBrake:1,grounded:true,supportedWheels:4,
  wheels:allWheels,
},1/60,options);
assert(reverseCoast.engineForce===0&&reverseCoast.longitudinalSpeed>-5,
  'automatic reverse braking still fought hidden full reverse throttle');

const shifted=run({...atRest,longitudinalSpeed:40,gear:1,engineRpm:6500},.4,
  {throttle:1});
assert(shifted.gear>1,'automatic gearbox did not upshift at the stock red line');
assert(shifted.wheelRotations.some(value=>Math.abs(value)>1),
  'independent wheel rotation did not follow travelled distance');
assert(shifted.wheelRotations.every(value=>value>0),
  'forward wheel rotation uses the wrong decoded axle direction');

const stockPull=run({...atRest},1,{throttle:1});
const strongerPull=run({...atRest},1,{throttle:1},{tuning:{acceleration:1.5}});
assert(strongerPull.longitudinalSpeed>stockPull.longitudinalSpeed,
  'engine-force tuning does not affect acceleration');
const heavierPull=run({...atRest},1,{throttle:1},{tuning:{mass:1.5}});
assert(heavierPull.longitudinalSpeed<stockPull.longitudinalSpeed,
  'car-weight tuning does not affect acceleration');

let collision={heading:0,longitudinalSpeed:20,lateralSpeed:4};
collision={...collision,...handling.resolveCollision(collision,{x:-1,y:0})};
assert(collision.longitudinalSpeed===0&&Math.abs(collision.lateralSpeed-4)<1e-9,
  'wall response did not remove only the inward velocity');

let airborne={heading:0,longitudinalSpeed:30,lateralSpeed:2,yawRate:.8};
const initialWorldVelocity=[30,2];
airborne=run(airborne,1,{
  steer:-1,braking:true,grounded:false,supportedWheels:0,wheels:allWheels.map(()=>({grounded:false})),
});
const worldVelocity=[
  Math.cos(airborne.heading)*airborne.longitudinalSpeed-Math.sin(airborne.heading)*airborne.lateralSpeed,
  Math.sin(airborne.heading)*airborne.longitudinalSpeed+Math.cos(airborne.heading)*airborne.lateralSpeed,
];
assert(airborne.heading>.7&&airborne.yawRate>0,
  'airborne chassis lost its existing angular momentum');
assert(Math.hypot(worldVelocity[0]-initialWorldVelocity[0],worldVelocity[1]-initialWorldVelocity[1])<1,
  'air steering or braking redirected the inertial flight path');

const suspensionOptions={...options,
  suspensionCandidate:{spring:[1.7,1.4],damper:[1.1,.95],cgHeight:.5}};
const previousContact={contactHeight:0,contactNormal:[0,0,1],contactKind:'visual',
  contactSource:'road',missTime:0};
const stableContact=handling.selectStableSurfaceContact([
  {height:.04,normal:[0,0,1],kind:'visual',source:'road',triangle:2},
  {height:.38,normal:[-.7,0,.7],kind:'visual',source:'overlap',triangle:8},
],previousContact);
assert(stableContact?.triangle===2,
  'surface continuity selected a nearby overlapping high triangle');
assert(handling.selectStableSurfaceContact([
  {height:.38,normal:[0,0,1],kind:'visual',source:'overlap'},
],previousContact)===null,
  'surface continuity accepted an impossible one-frame upward step');
assert(handling.selectStableSurfaceContact([
  {height:.38,normal:[0,0,1],kind:'visual',source:'overlap'},
],{...previousContact,missTime:.3})?.height===.38,
  'expired contact history prevented a legitimate new surface acquisition');
const suspensionSupport=heights=>({
  wheels:heights.map((height,index)=>({index,grounded:height!==null,
    contact:height===null?null:{height,normal:[0,0,1]}})),
  contacts:heights.filter(height=>height!==null).map(()=>({})),
});
const suspensionSupportForPlane=(state,slope,groundOffset=0)=>({
  wheels:handling.wheelReferencePoints(state,options.wheelContacts,groundOffset)
    .map((reference,index)=>({index,grounded:true,reference,
      contact:{height:slope*reference.x,normal:[-slope,0,1]}})),
  contacts:options.wheelContacts.map(()=>({})),
});
function runSuspension(state,seconds,support,tuning={}){
  const dt=1/240;
  for(let elapsed=0;elapsed<seconds;elapsed+=dt){
    state={...state,...handling.suspensionStep(state,support,dt,
      {...suspensionOptions,tuning})};
  }
  return state;
}

const flat=suspensionSupport([0,0,0,0]);
let vertical=runSuspension({z:0,vz:0,pitch:0,roll:0,pitchRate:0,rollRate:0,
  grounded:true},2,flat);
assert(vertical.grounded&&vertical.groundedWheels===4,
  'four independent springs lost flat-road contact');
assert(Math.abs(vertical.z)<.003&&Math.abs(vertical.vz)<.003
  &&Math.abs(vertical.pitch)<.003&&Math.abs(vertical.roll)<.003,
  'stock spring preload does not hold mass in static equilibrium');
assert(Math.abs(vertical.normalLoads.reduce((sum,value)=>sum+value,0)-1220*9.81)<2,
  'wheel normal loads do not sum to vehicle weight on level ground');

const bump=runSuspension({...vertical},.18,suspensionSupport([.12,0,0,0]));
assert(bump.roll>0&&bump.pitch>0,
  'independent suspension did not react to a front-left bump');
assert(Math.max(...bump.normalLoads)-Math.min(...bump.normalLoads)>100,
  'terrain did not redistribute tyre normal loads');

const leftBump=runSuspension({...vertical},.12,suspensionSupport([.1,0,0,0]));
const rightBump=runSuspension({...vertical},.12,suspensionSupport([0,.1,0,0]));
assert(leftBump.roll>0&&rightBump.roll<0
  &&Math.abs(leftBump.roll+rightBump.roll)<.004,
  'left/right wheel order or chassis roll sign is inverted/asymmetric');
const rolledLeft=runSuspension({...vertical,roll:.09,rollRate:0},.3,flat);
const rolledRight=runSuspension({...vertical,roll:-.09,rollRate:0},.3,flat);
assert(Math.abs(rolledLeft.roll)<.09&&Math.abs(rolledRight.roll)<.09
  &&Math.abs(rolledLeft.roll+rolledRight.roll)<.004,
  'flat-road suspension does not restore mirrored chassis roll toward level');
const invertedRoll=runSuspension({...vertical,roll:.09,rollRate:0},.12,flat,
  {rollResponse:-1});
assert(invertedRoll.roll>.09,
  'signed roll-response diagnostic does not actually invert the force mapping');
const slowYaw=run({...atRest,longitudinalSpeed:18},.25,{steer:.45,throttle:1},
  {tuning:{yawInertia:2}});
const quickYaw=run({...atRest,longitudinalSpeed:18},.25,{steer:.45,throttle:1},
  {tuning:{yawInertia:.5}});
assert(Math.abs(slowYaw.yawRate)<Math.abs(quickYaw.yawRate),
  'yaw-inertia tuning does not change chassis rotation response');

const pitched={x:0,y:0,z:0,heading:0,pitch:Math.atan(.18),roll:0,
  vz:0,pitchRate:0,rollRate:0,grounded:true};
const pitchedReferences=handling.wheelReferencePoints(pitched,
  [[1.39,.821,.12,.32],[1.39,-.821,.12,.32],[-1.049,-.801,.12,.32],[-1.049,.801,.12,.32]],.2);
assert(pitchedReferences[0].z>pitchedReferences[2].z
  &&pitchedReferences[0].x<pitchedReferences[0].forward,
  'wheel contact references did not follow the pitched chassis transform');
let slope={...pitched};
for(let index=0;index<480;index++){
  const support=suspensionSupportForPlane(slope,.18,.3135);
  slope={...slope,...handling.suspensionStep(slope,support,1/240,
    {...suspensionOptions,groundOffset:.3135})};
}
assert(slope.groundedWheels===4&&Math.abs(slope.z)<.035
  &&Math.abs(slope.pitch-Math.atan(.18))<.04,
  'continuous uphill support collapsed or made the chassis settle through the slope');
assert(Math.abs(slope.vz)<.05&&Math.abs(slope.pitchRate)<.05,
  'fixed-step uphill suspension retained visible wheel chatter');

function runMovingSlope(slopeAmount,tuning={}){
  const dt=1/240,speed=15;
  let state={x:0,y:0,z:0,heading:0,pitch:Math.atan(slopeAmount),roll:0,
    vz:slopeAmount*speed,pitchRate:0,rollRate:0,grounded:true};
  for(let index=0;index<1200;index++){
    const probe={...state,x:state.x+speed*dt};
    const support=suspensionSupportForPlane(probe,slopeAmount,.3135);
    state={...state,...handling.suspensionStep(state,support,dt,
      {...suspensionOptions,groundOffset:.3135,tuning}),x:probe.x};
  }
  return state;
}
for(const slopeAmount of [.12,-.12]){
  const moving=runMovingSlope(slopeAmount);
  const roadHeight=slopeAmount*moving.x;
  assert(moving.groundedWheels===4&&Math.abs(moving.z-roadHeight)<.045,
    `${slopeAmount>0?'uphill':'downhill'} motion made the chassis leave its ride height`);
  assert(Math.abs(moving.vz-slopeAmount*15)<.08,
    `${slopeAmount>0?'uphill':'downhill'} translation was mistaken for damper motion`);
}
const hardUphill=runMovingSlope(.12,{frontSpring:2.5,rearSpring:2.5,
  frontDamping:2.5,rearDamping:2.5});
assert(hardUphill.groundedWheels===4&&Math.abs(hardUphill.z-.12*hardUphill.x)<.06,
  'hard suspension tune bottoms out while moving uphill');

let launch={z:2,vz:2,pitch:0,roll:0,pitchRate:0,rollRate:0,grounded:true};
launch={...launch,...handling.suspensionStep(launch,suspensionSupport([null,null,null,null]),
  1/60,suspensionOptions)};
assert(launch.launched&&!launch.grounded&&launch.z>2,
  'unsupported crest kept artificial ground contact');
let flight={...launch};
const startVz=flight.vz;
for(let index=0;index<60;index++)flight={...flight,...handling.suspensionStep(
  flight,suspensionSupport([null,null,null,null]),1/60,suspensionOptions)};
assert(Math.abs((flight.vz-startVz)+9.81)<.02,'airborne gravity is not 9.81 m/s²');

let heavyGravity={...launch};
for(let index=0;index<60;index++)heavyGravity={...heavyGravity,
  ...handling.suspensionStep(heavyGravity,suspensionSupport([null,null,null,null]),
    1/60,{...suspensionOptions,tuning:{gravity:1.5}})};
assert(heavyGravity.vz<flight.vz-4.8,'gravity tuning does not affect ballistic flight');

const rising=handling.suspensionStep({z:.5,vz:3,pitch:0,roll:0,grounded:true},
  flat,1/60,suspensionOptions);
assert(!rising.grounded&&rising.vz<3&&rising.vz>2.8,
  'road contact pulled an ascending chassis down over a crest');
const underSurface=handling.suspensionStep({z:-1,vz:6,pitch:0,roll:0,grounded:false},
  flat,1/60,suspensionOptions);
assert(!underSurface.grounded,'one-sided road surface teleported a car up from below');

const rolling=handling.suspensionStep({z:2,vz:0,pitch:0,roll:.89,
  pitchRate:0,rollRate:1,grounded:false},suspensionSupport([null,null,null,null]),
1/30,suspensionOptions);
assert(rolling.roll>.9&&rolling.rollRate>.95,
  'airborne chassis still freezes at the former inclination clamp');
const turtle=handling.suspensionStep({z:0,vz:0,pitch:0,roll:Math.PI,
  pitchRate:0,rollRate:0,grounded:false},flat,1/60,suspensionOptions);
assert(!turtle.grounded&&turtle.groundedWheels===0,
  'upside-down suspension reached through the chassis and held the car on its tyres');
const extended=handling.suspensionStep({z:2,vz:0,pitch:0,roll:0,
  pitchRate:0,rollRate:0,grounded:true,
  suspensionState:[0,1,2,3].map(()=>({...previousContact,grounded:true,
    offset:.2,gap:.1}))},suspensionSupport([null,null,null,null]),1/240,
  suspensionOptions);
assert(extended.suspensionOffsets.every(offset=>offset>.18)
  &&extended.suspensionState.every(wheel=>!wheel.grounded&&wheel.missTime>0),
  'brief loss of contact snapped the rendered wheel travel to neutral');
const unreachable=handling.suspensionStep({z:0,vz:0,pitch:0,roll:0,
  pitchRate:0,rollRate:0,grounded:true,
  suspensionState:[0,1,2,3].map(()=>({...previousContact,grounded:true,
    offset:0,gap:0}))},suspensionSupport([.5,.5,.5,.5]),1/240,
  suspensionOptions);
assert(unreachable.suspensionState.every(wheel=>wheel&&!wheel.grounded
  &&wheel.missTime>0&&wheel.contactHeight===0),
  'an unreachable contact discarded continuity history before reacquisition');
const turtlePoints=handling.chassisContactPoints({x:0,y:0,z:0,heading:0,
  pitch:0,roll:Math.PI},[4.52,1.69,1.29],.2335,
{min:[-2.05,-.94,-.08],max:[2.34,.94,1.05]});
assert(Math.min(...turtlePoints.map(point=>point.z))<-1.2,
  'roof contact points do not rotate under an upside-down chassis');
const bodyImpact=handling.resolveChassisGroundContact({vz:-3,pitchRate:0,rollRate:0},
  [{forward:1,left:.5,penetration:.08}],suspensionOptions);
assert(bodyImpact.vz>-3&&bodyImpact.pitchRate>0&&bodyImpact.rollRate>0,
  'off-centre chassis landing did not produce a mass/inertia contact impulse');

const reset=handling.resetState({x:12,y:-8,z:4,heading:.4,grounded:true,groundedWheels:4});
assert(reset.x===12&&reset.y===-8&&reset.z===4&&reset.grounded,
  'reset discarded its newly selected road spawn');
assert(reset.longitudinalSpeed===0&&reset.lateralSpeed===0&&reset.vz===0
  &&reset.surfaceVz===0&&reset.yawRate===0&&reset.airTime===0
  &&reset.reverseMode===false&&reset.reverseHold===0
  &&reset.serviceBrake===0&&reset.handbrake===0&&reset.chassisGrounded===false,
  'reset left stale linear, vertical, or angular state behind');
assert(reset.suspensionState.length===4&&reset.suspensionState.every(value=>value===null),
  'reset retained stale suspension contact history');

console.log('PC drive four-wheel and airborne regression checks passed');

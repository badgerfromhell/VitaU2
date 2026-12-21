'use strict';

const PcDriveHandling=(()=>{
  const clamp=(value,min,max)=>Math.max(min,Math.min(max,value));
  const approach=(value,target,amount)=>value<target
    ?Math.min(target,value+amount)
    :Math.max(target,value-amount);
  const wrapAngle=value=>Math.atan2(Math.sin(value),Math.cos(value));

  function wheelbase(wheelContacts){
    if(!wheelContacts?.length)return 2.45;
    const positions=wheelContacts.map(point=>point[0]);
    return Math.max(1.8,Math.max(...positions)-Math.min(...positions));
  }

  function normaliseWheels(wheelContacts,tyreWidths){
    const fallback=[[1.22,.81],[1.22,-.81],[-1.22,-.81],[-1.22,.81]];
    return fallback.map((point,index)=>({
      x:wheelContacts?.[index]?.[0]??point[0],
      y:wheelContacts?.[index]?.[1]??point[1],
      width:tyreWidths?.[index]??.205,
      front:index<2,
      rear:index>=2,
    }));
  }

  function chassisFrame(state){
    const heading=state.heading||0,pitch=state.pitch||0,roll=state.roll||0;
    const c=Math.cos(heading),s=Math.sin(heading);
    const cp=Math.cos(pitch),sp=Math.sin(pitch),cr=Math.cos(roll),sr=Math.sin(roll);
    const forward=[c*cp,s*cp,sp];
    const left=[-s*cr-c*sp*sr,c*cr-s*sp*sr,cp*sr];
    const up=[
      forward[1]*left[2]-forward[2]*left[1],
      forward[2]*left[0]-forward[0]*left[2],
      forward[0]*left[1]-forward[1]*left[0],
    ];
    const length=Math.hypot(...up)||1;
    return{forward,left,up:up.map(value=>value/length)};
  }

  function selectStableSurfaceContact(candidates,previous,options={}){
    if(!candidates?.length)return null;
    const historyAge=previous?.missTime??0;
    const hasHistory=Number.isFinite(previous?.contactHeight)&&historyAge<=.22;
    const maxRise=options.maxRise??.16,maxDrop=options.maxDrop??1.2;
    let eligible=candidates;
    if(hasHistory){
      eligible=candidates.filter(candidate=>{
        const delta=candidate.height-previous.contactHeight;
        return delta<=maxRise&&delta>=-maxDrop;
      });
      if(!eligible.length)return null;
    }
    const previousNormal=previous?.contactNormal;
    const score=candidate=>{
      if(!hasHistory)return(candidate.kind==='visual'?0:100)-candidate.height;
      const height=Math.abs(candidate.height-previous.contactHeight);
      const normal=previousNormal&&candidate.normal
        ?1-clamp(previousNormal[0]*candidate.normal[0]
          +previousNormal[1]*candidate.normal[1]
          +previousNormal[2]*candidate.normal[2],-1,1):0;
      const source=candidate.source===previous.contactSource?0:.018;
      const layer=candidate.kind===previous.contactKind?0:.012;
      return height+normal*.08+source+layer;
    };
    return eligible.reduce((best,candidate)=>score(candidate)<score(best)?candidate:best);
  }

  // This is the common zero-compression tyre contact reference used by both
  // the physics probes and the rendered wheel transforms. Keeping it in one
  // place prevents a pitched chassis from querying the old flat footprint.
  function wheelReferencePoints(state,wheelContacts,groundOffset=0){
    const frame=chassisFrame(state);
    return normaliseWheels(wheelContacts).map((wheel,index)=>{
      const mount=wheelContacts?.[index]||[wheel.x,wheel.y,0,.3135];
      const vertical=(mount[2]||0)+groundOffset-(mount[3]??.3135);
      return{
        x:(state.x||0)+frame.forward[0]*wheel.x+frame.left[0]*wheel.y+frame.up[0]*vertical,
        y:(state.y||0)+frame.forward[1]*wheel.x+frame.left[1]*wheel.y+frame.up[1]*vertical,
        z:(state.z||0)+frame.forward[2]*wheel.x+frame.left[2]*wheel.y+frame.up[2]*vertical,
        forward:wheel.x,left:wheel.y,vertical,index,
      };
    });
  }

  // Points on both the floor and roof of the physical chassis. Unlike the
  // suspension probes these remain meaningful on a side or upside down, so a
  // landed shell can collide, roll and settle instead of becoming frozen at
  // an inclination limit or passing through the road.
  function chassisContactPoints(state,body=[4.52,1.69,1.29],groundOffset=0,bounds=null){
    const frame=chassisFrame(state);
    const halfLength=body[0]*.46,halfWidth=body[1]*.48;
    const low=bounds?.min?.[2]??(.18-groundOffset);
    const high=bounds?.max?.[2]??(Math.min(body[2],1.18)-groundOffset);
    const points=[];
    for(const forward of [-halfLength,0,halfLength]){
      for(const left of [-halfWidth,0,halfWidth]){
        for(const vertical of [low,high]){
          points.push({
            x:(state.x||0)+frame.forward[0]*forward+frame.left[0]*left
              +frame.up[0]*(vertical+groundOffset),
            y:(state.y||0)+frame.forward[1]*forward+frame.left[1]*left
              +frame.up[1]*(vertical+groundOffset),
            z:(state.z||0)+frame.forward[2]*forward+frame.left[2]*left
              +frame.up[2]*(vertical+groundOffset),
            forward,left,vertical,
          });
        }
      }
    }
    return points;
  }

  function resolveChassisGroundContact(state,contacts,options={}){
    if(!contacts?.length)return{};
    const tuning=options.tuning||options;
    const mass=(options.mass??1220)*(tuning.mass??1);
    const body=options.body??[4.52,1.69,1.29];
    const inertiaPitch=mass*(body[0]*body[0]+body[2]*body[2])/12;
    const inertiaRoll=mass*(body[1]*body[1]+body[2]*body[2])/12;
    let vz=state.vz||0,pitchRate=state.pitchRate||0,rollRate=state.rollRate||0;
    const deepest=Math.max(...contacts.map(contact=>contact.penetration||0));
    // Resolve only the points sharing the active contact patch. Repeatedly
    // damping the whole chassis at 240 Hz was the source of the rigid landing.
    for(const contact of contacts
      .filter(contact=>(contact.penetration||0)>=deepest-.035)
      .sort((a,b)=>(b.penetration||0)-(a.penetration||0))
      .slice(0,4)){
      const pointVz=vz+pitchRate*contact.forward+rollRate*contact.left;
      if(pointVz>=0)continue;
      const inverseMass=1/mass
        +contact.forward*contact.forward/inertiaPitch
        +contact.left*contact.left/inertiaRoll;
      const impulse=-pointVz/Math.max(1e-7,inverseMass);
      vz+=impulse/mass;
      pitchRate+=impulse*contact.forward/inertiaPitch;
      rollRate+=impulse*contact.left/inertiaRoll;
    }
    return{vz,pitchRate:clamp(pitchRate,-3,3),rollRate:clamp(rollRate,-3,3)};
  }

  function torqueAt(curve,rpm){
    if(!curve?.length)return 0;
    if(rpm<=curve[0][0])return curve[0][1];
    for(let index=1;index<curve.length;index++){
      if(rpm>curve[index][0])continue;
      const left=curve[index-1],right=curve[index];
      const amount=(rpm-left[0])/Math.max(1,right[0]-left[0]);
      return left[1]+(right[1]-left[1])*amount;
    }
    return curve[curve.length-1][1];
  }

  function ackermannAngles(center,wheels){
    if(Math.abs(center)<1e-5)return[0,0,0,0];
    const fronts=wheels.filter(wheel=>wheel.front);
    const wb=wheelbase(wheels.map(wheel=>[wheel.x,wheel.y]));
    const track=Math.abs((fronts[0]?.y??.81)-(fronts[1]?.y??-.81));
    const sign=Math.sign(center);
    const radius=wb/Math.max(.05,Math.tan(Math.abs(center)));
    const inside=Math.atan(wb/Math.max(.35,radius-track*.5));
    const outside=Math.atan(wb/(radius+track*.5));
    return wheels.map(wheel=>{
      if(!wheel.front)return 0;
      const isInside=sign*wheel.y>0;
      return sign*(isInside?inside:outside);
    });
  }

  function automaticDriveControls(state,actions,dt){
    const forward=clamp(actions.forward||0,0,1);
    const back=clamp(actions.back||0,0,1);
    const handbrake=clamp(actions.handbrake||0,0,1);
    const speed=state.longitudinalSpeed||0;
    let reverseMode=Boolean(state.reverseMode||state.gear===-1&&speed<-.12);
    let reverseHold=Math.max(0,state.reverseHold||0);
    let serviceBrake=clamp(actions.serviceBrake||0,0,1);
    let throttle=0;

    if(forward>.02){
      reverseHold=0;
      if(speed<-.45||reverseMode&&speed<-.12){
        serviceBrake=Math.max(serviceBrake,forward);
      }else{
        reverseMode=false;
        throttle=forward;
      }
    }else if(back>.02){
      if(speed>.45&&!reverseMode){
        reverseHold=0;
        serviceBrake=Math.max(serviceBrake,back);
      }else{
        reverseHold+=dt;
        if(speed<-.12||reverseMode||Math.abs(speed)<.45&&reverseHold>=.12){
          reverseMode=true;
          throttle=back;
        }else serviceBrake=Math.max(serviceBrake,back);
      }
    }else{
      reverseHold=0;
      // Releasing reverse behaves like the game's arcade automatic: brake the
      // backwards roll to rest instead of coasting indefinitely in R.
      if(reverseMode&&speed<-.12)serviceBrake=Math.max(serviceBrake,1);
      else if(Math.abs(speed)<=.12)reverseMode=false;
    }

    return{throttle,reverse:reverseMode,serviceBrake,handbrake,
      reverseMode,reverseHold};
  }

  function step(state,input,dt,options={}){
    const tuning=options.tuning||{};
    const mass=(options.mass??1220)*(tuning.mass??1);
    const body=options.body??[4.52,1.69,1.29];
    const wheels=normaliseWheels(options.wheelContacts,options.tyreWidths);
    const inertia=mass*(body[0]*body[0]+body[1]*body[1])/12
      *Math.max(.1,tuning.yawInertia??1);
    const rearDrive=clamp(options.rearDrive??1,0,1);
    const requestedSteer=clamp(input.steer||0,-1,1);
    const steeringInput=approach(
      state.steeringInput||0,
      requestedSteer,
      (Math.abs(requestedSteer)>Math.abs(state.steeringInput||0)?3.2:4.8)
        *(tuning.steeringSlew??1)*dt,
    );
    const speedScale=clamp(1-Math.abs(state.longitudinalSpeed||0)/95,.34,1);
    const steerAngle=steeringInput*.58*(options.steerRatio??1)
      *(tuning.steering??1)*speedScale;
    const steerAngles=ackermannAngles(steerAngle,wheels);
    const grounded=Boolean(input.grounded);
    let longitudinal=state.longitudinalSpeed??state.speed??0;
    let lateral=state.lateralSpeed||0;
    let yawRate=state.yawRate||0;
    const heading=state.heading||0;
    const supportStates=input.wheels||[];
    const normalLoads=wheels.map((wheel,index)=>{
      const previous=state.normalLoads?.[index]??0;
      const supplied=supportStates[index]?.normalLoad??0;
      return Math.max(0,supplied>1?supplied
        :(previous>1?previous
          :(grounded&&supportStates[index]?.grounded
            ?mass*9.81*(tuning.gravity??1)/4:0)));
    });
    const supported=wheels.map((wheel,index)=>normalLoads[index]>1&&Boolean(
      supportStates[index]?.grounded??(index<(input.supportedWheels??0)),
    ));
    const supportedCount=supported.filter(Boolean).length;
    const gravity=9.81*(tuning.gravity??1);
    const mu=1.12*(tuning.grip??1);
    const engine=options.engine||{idleRpm:800,redLineRpm:6500,limiterRpm:7000};
    const gearbox=options.gearbox||{finalDrive:4.083,reverse:-3.657,gears:[3.321,1.902,1.308,1,.9]};
    const gears=gearbox.gears?.length?gearbox.gears:[3.321,1.902,1.308,1,.9];
    const drivenWheels=wheels.filter(wheel=>wheel.rear?rearDrive>0:(1-rearDrive)>0);
    const drivenRadius=drivenWheels.reduce((sum,wheel,index)=>sum+(options.wheelContacts?.[wheels.indexOf(wheel)]?.[3]??.3135),0)
      /Math.max(1,drivenWheels.length);
    let gear=clamp(Math.round(state.gear||1),1,gears.length);
    let shiftTime=Math.max(0,(state.shiftTime||0)-dt);
    const reverse=Boolean(input.reverse);
    let ratio=Math.abs(reverse?gearbox.reverse:gears[gear-1]);
    const wheelRpm=Math.abs(longitudinal)/Math.max(.1,drivenRadius)*60/(Math.PI*2);
    let engineRpm=Math.max(engine.idleRpm,wheelRpm*ratio*gearbox.finalDrive);
    if(!reverse&&shiftTime<=0){
      if(engineRpm>engine.redLineRpm*.96&&gear<gears.length){gear++;shiftTime=.16;}
      else if(engineRpm<Math.max(engine.idleRpm*1.75,engine.redLineRpm*.38)&&gear>1){gear--;shiftTime=.12;}
      ratio=gears[gear-1];
      engineRpm=Math.max(engine.idleRpm,wheelRpm*ratio*gearbox.finalDrive);
    }
    // A direct caller that only sets `reverse:true` keeps the original
    // full-pedal behaviour.  The runtime supplies an explicit zero while its
    // automatic gearbox is braking a backwards roll, so braking and reverse
    // drive can no longer fight each other.
    const pedal=reverse?clamp(input.throttle??1,0,1):clamp(input.throttle||0,0,1);
    const limited=engineRpm>=engine.limiterRpm;
    const engineTorque=limited?0:torqueAt(options.torqueCurve,Math.min(engineRpm,engine.limiterRpm));
    const shiftFactor=shiftTime>0?.18:1;
    const totalDrive=(reverse?-1:1)*pedal*engineTorque*ratio*gearbox.finalDrive*.86
      *(tuning.acceleration??1)
      /Math.max(.1,drivenRadius)*shiftFactor;
    const serviceBrake=clamp(input.serviceBrake??Number(Boolean(input.braking)),0,1);
    const handbrake=clamp(input.handbrake||0,0,1);
    const brakeForce=serviceBrake*mass*11.5;
    const rearSupportedCount=wheels.filter((wheel,index)=>wheel.rear&&supported[index]).length;
    const handbrakeForce=handbrake*mass*8.5;
    let forceX=0;
    let forceY=0;
    let torque=0;
    const wheelStates=[];
    const wheelForceY=[];
    const wheelRotations=[...(state.wheelRotations||[0,0,0,0])];

    if(grounded&&supportedCount){
      for(let index=0;index<wheels.length;index++){
        const wheel=wheels[index];
        const active=supported[index];
        const angle=steerAngles[index];
        const cos=Math.cos(angle);
        const sin=Math.sin(angle);
        const localX=longitudinal-yawRate*wheel.y;
        const localY=lateral+yawRate*wheel.x;
        const wheelX=cos*localX+sin*localY;
        const wheelY=-sin*localX+cos*localY;
        const slip=Math.atan2(wheelY,Math.max(.9,Math.abs(wheelX)));
        const drivenShare=wheel.rear
          ?rearDrive/2
          :(1-rearDrive)/2;
        let fx=active?totalDrive*drivenShare:0;
        if(active&&brakeForce){
          fx-=Math.sign(wheelX||longitudinal||1)*brakeForce/supportedCount;
        }
        const frontResponse=wheel.front?(tuning.frontResponse??1):1;
        const stiffness=24800*(tuning.cornering??1)*frontResponse*(wheel.width/.205);
        const slipForce=-stiffness*slip;
        const staticForce=-wheelY*7200*(tuning.lowSpeedHold??1)*(wheel.width/.205);
        const dynamicBlend=clamp((Math.abs(wheelX)-1)/3,0,1);
        const nominalLoad=Math.max(1,mass*gravity/4);
        const loadRatio=normalLoads[index]/nominalLoad;
        const speedAlignment=clamp((Math.abs(wheelX)-2)/10,0,1);
        const alignmentForce=-wheelY*1050*(tuning.alignment??1)
          *loadRatio*speedAlignment;
        const wantedFy=active
          ?staticForce+(slipForce-staticForce)*dynamicBlend
            +alignmentForce
          :0;
        const previousFy=state.wheelForceY?.[index]||0;
        let fy=previousFy+(wantedFy-previousFy)
          *(1-Math.exp(-dt/(.075*(tuning.relaxation??1))));
        const axleGrip=wheel.rear
          ?(tuning.rearGrip??1)*(1-.84*handbrake)
          :(tuning.frontGrip??1);
        const grip=active?mu*normalLoads[index]*axleGrip:0;
        const magnitude=Math.hypot(fx,fy);
        let saturated=magnitude>grip&&grip>0;
        if(magnitude>grip&&magnitude>0){
          const scale=grip/magnitude;
          fx*=scale;
          fy*=scale;
        }
        if(active&&wheel.rear&&handbrakeForce){
          fx-=Math.sign(wheelX||longitudinal||1)
            *handbrakeForce/Math.max(1,rearSupportedCount);
          const postBrakeMagnitude=Math.hypot(fx,fy);
          saturated||=postBrakeMagnitude>grip&&grip>0;
          if(postBrakeMagnitude>grip&&postBrakeMagnitude>0){
            const scale=grip/postBrakeMagnitude;
            fx*=scale;
            fy*=scale;
          }
        }
        const bodyFx=cos*fx-sin*fy;
        const bodyFy=sin*fx+cos*fy;
        forceX+=bodyFx;
        forceY+=bodyFy;
        torque+=wheel.x*bodyFy-wheel.y*bodyFx;
        wheelForceY.push(fy);
        const radius=options.wheelContacts?.[index]?.[3]??.3135;
        // The decoded wheel mesh uses +Y as its axle. Positive rotation moves
        // the bottom of the tyre rearward while the car travels forward.
        if(!(active&&wheel.rear&&handbrake>.05)){
          wheelRotations[index]=(wheelRotations[index]||0)+wheelX/Math.max(.1,radius)*dt;
        }
        wheelStates.push({
          grounded:active,
          driven:drivenShare>0,
          driveShare:drivenShare,
          steerAngle:angle,
          slipAngle:slip,
          forceX:bodyFx,
          forceY:bodyFy,
          normalLoad:normalLoads[index],
          saturated,
        });
      }

      // Body-frame integration includes the rotating-frame terms. This keeps
      // velocity inertial while the chassis yaws instead of dragging the car
      // around a single artificial travel angle.
      const accelX=forceX/mass+yawRate*lateral;
      const accelY=forceY/mass-yawRate*longitudinal;
      longitudinal+=accelX*dt;
      lateral+=accelY*dt;
      yawRate+=torque/inertia*dt;
      const rolling=pedal?.018:.032;
      longitudinal=approach(longitudinal,0,rolling*gravity*dt);
      longitudinal-=Math.sign(longitudinal)*Math.min(Math.abs(longitudinal),.42*longitudinal*longitudinal/mass*dt);
      if(Math.abs(longitudinal)<2.5&&Math.abs(steeringInput)<.08){
        lateral=approach(lateral,0,2.6*(tuning.lowSpeedHold??1)*dt);
        yawRate=approach(yawRate,0,1.65*(tuning.yawRecovery??1)*dt);
      }
      const maximumYaw=clamp(2.5-Math.abs(longitudinal)*.022,1.2,2.5);
      yawRate=clamp(yawRate,-maximumYaw,maximumYaw);
    }else{
      // In flight tyres provide no steering or braking authority. Preserve the
      // world-space flight direction while body yaw evolves independently.
      const oldCos=Math.cos(heading);
      const oldSin=Math.sin(heading);
      const worldX=oldCos*longitudinal-oldSin*lateral;
      const worldY=oldSin*longitudinal+oldCos*lateral;
      yawRate*=Math.exp(-.06*dt);
      const nextHeading=heading+yawRate*dt;
      const nextCos=Math.cos(nextHeading);
      const nextSin=Math.sin(nextHeading);
      const damping=Math.exp(-.025*dt);
      longitudinal=(nextCos*worldX+nextSin*worldY)*damping;
      lateral=(-nextSin*worldX+nextCos*worldY)*damping;
      for(let index=0;index<wheels.length;index++){
        wheelForceY.push((state.wheelForceY?.[index]||0)*Math.exp(-dt/.05));
        wheelStates.push({grounded:false,driven:index>=2&&rearDrive>.5,driveShare:0,
          steerAngle:steerAngles[index],slipAngle:0,forceX:0,forceY:0,
          normalLoad:0,saturated:false});
      }
    }

    const nextHeading=heading+yawRate*dt;
    const cos=Math.cos(nextHeading);
    const sin=Math.sin(nextHeading);
    const velocityX=cos*longitudinal-sin*lateral;
    const velocityY=sin*longitudinal+cos*lateral;
    return{
      heading:nextHeading,
      longitudinalSpeed:longitudinal,
      lateralSpeed:lateral,
      speed:longitudinal,
      velocityX,
      velocityY,
      yawRate,
      steeringInput,
      wheelForceY,
      wheelRotations,
      forceX,
      forceY,
      engineForce:grounded?totalDrive:0,
      serviceBrake,
      handbrake,
      gear:reverse?-1:gear,
      engineRpm,
      shiftTime,
      slipAngle:Math.atan2(lateral,Math.max(1,Math.abs(longitudinal))),
      wheelStates,
    };
  }

  function resolveCollision(state,normal){
    const heading=state.heading||0;
    const cos=Math.cos(heading);
    const sin=Math.sin(heading);
    let worldX=cos*(state.longitudinalSpeed||0)-sin*(state.lateralSpeed||0);
    let worldY=sin*(state.longitudinalSpeed||0)+cos*(state.lateralSpeed||0);
    const inward=worldX*normal.x+worldY*normal.y;
    if(inward<0){
      worldX-=normal.x*inward;
      worldY-=normal.y*inward;
    }
    return{
      longitudinalSpeed:cos*worldX+sin*worldY,
      lateralSpeed:-sin*worldX+cos*worldY,
      velocityX:worldX,
      velocityY:worldY,
    };
  }

  function resetState(spawn){
    return{
      ...spawn,
      speed:0,longitudinalSpeed:0,lateralSpeed:0,
      vz:0,surfaceVz:0,yawRate:0,slipAngle:0,
      steeringInput:0,wheelForceY:[0,0,0,0],wheelRotations:[0,0,0,0],
      gear:1,engineRpm:800,shiftTime:0,
      reverseMode:false,reverseHold:0,
      forceX:0,forceY:0,engineForce:0,serviceBrake:0,handbrake:0,
      wheelStates:[],normalLoads:[0,0,0,0],suspensionOffsets:[0,0,0,0],
      suspensionState:[null,null,null,null],
      pitchRate:0,rollRate:0,airTime:0,blocked:false,chassisGrounded:false,
    };
  }

  function suspensionStep(state,support,dt,options={}){
    const tuning=options.tuning||options;
    const mass=(options.mass??1220)*(tuning.mass??1);
    const gravity=9.81*(tuning.gravity??1);
    const body=options.body??[4.52,1.69,1.29];
    const wheels=normaliseWheels(options.wheelContacts,options.tyreWidths);
    const candidate=options.suspensionCandidate||{};
    const stockSpring=candidate.spring||[1.7,1.4];
    const stockDamper=candidate.damper||[1,1];
    const springMean=Math.max(.01,(stockSpring[0]+stockSpring[1])*.5);
    const damperMean=Math.max(.01,(stockDamper[0]+stockDamper[1])*.5);
    const targetCompression=.105;
    const travel=.29;
    const baseK=mass*gravity/(4*targetCompression);
    const inertiaPitch=mass*(body[0]*body[0]+body[2]*body[2])/12;
    const inertiaRoll=mass*(body[1]*body[1]+body[2]*body[2])/12;
    const compression=[0,0,0,0],loads=[0,0,0,0],offsets=[0,0,0,0];
    const previousSuspension=state.suspensionState||[];
    const suspensionState=[null,null,null,null];
    const z=state.z||0,pitch=state.pitch||0,roll=state.roll||0;
    const vz=state.vz||0,pitchRate=state.pitchRate||0,rollRate=state.rollRate||0;
    const contacts=support?.wheels||[];
    const suspensionCanReachGround=chassisFrame(state).up[2]>.08;
    const springTune=[tuning.frontSpring??1,tuning.rearSpring??1];
    const damperTune=[tuning.frontDamping??1,tuning.rearDamping??1];
    const frontX=Math.max(...wheels.filter(wheel=>wheel.front).map(wheel=>wheel.x));
    const rearX=Math.min(...wheels.filter(wheel=>wheel.rear).map(wheel=>wheel.x));
    const axleSpan=Math.max(.1,frontX-rearX);
    const markMissing=(index,previous)=>{
      const previousOffset=previous?.offset||0;
      offsets[index]=approach(previousOffset,0,2.4*dt);
      const missTime=(previous?.missTime||0)+dt;
      suspensionState[index]=previous?{
        ...previous,grounded:false,gap:null,amount:0,rate:0,
        offset:offsets[index],pointVz:0,missTime,
        contactHeight:missTime<=.22?previous.contactHeight:null,
      }:{grounded:false,gap:null,amount:0,rate:0,offset:0,
        pointVz:0,missTime,contactHeight:null};
    };

    for(let index=0;index<wheels.length;index++){
      const wheel=wheels[index],previous=previousSuspension[index],contact=suspensionCanReachGround
        ?contacts[index]?.contact:null;
      if(!contact){
        markMissing(index,previous);
        continue;
      }
      const axle=wheel.front?0:1;
      const reference=contacts[index]?.reference;
      const plane=reference?.z??(z+pitch*wheel.x+roll*wheel.y);
      const gap=contact.height-plane;
      // A wheel may meet a surface from above through its finite travel. A
      // surface well above the reference plane is the underside/other side of
      // a one-way road and must never teleport the chassis upward.
      if(gap>travel+.04){markMissing(index,previous);continue}
      const pointVz=vz+pitchRate*wheel.x+rollRate*wheel.y;
      const k=baseK*(stockSpring[axle]/springMean)*springTune[axle];
      const nominalLoad=mass*gravity*(wheel.front?-rearX:frontX)/(axleSpan*2);
      const preload=nominalLoad/Math.max(1,k);
      if(gap < -preload){markMissing(index,previous);continue}
      const amount=clamp(preload+gap,0,travel);
      const quarterMass=mass/4;
      const critical=2*Math.sqrt(k*quarterMass);
      const c=.68*critical*(stockDamper[axle]/damperMean)*damperTune[axle];
      compression[index]=amount;
      const bumpStart=travel*.78;
      const bump=amount>bumpStart
        ?baseK*5*Math.pow((amount-bumpStart)/(travel-bumpStart),2)
        :0;
      const continuous=Boolean(previous?.grounded)
        &&Math.abs(gap-previous.gap)<.18;
      // Damping belongs to suspension travel, not world vertical velocity.
      // On a slope a translating chassis and its contact patch rise together;
      // treating that shared motion as damper velocity made the body sink
      // uphill and float downhill. The gap derivative is their relative speed.
      const compressionRate=continuous
        ?clamp((gap-previous.gap)/Math.max(dt,1e-5),-7,7)
        :0;
      // A unilateral suspension can push only. Capping a single-wheel impulse
      // prevents a contact transition from exploding pitch/roll while the
      // fixed-step runtime gives the spring enough temporal resolution.
      loads[index]=clamp(k*amount+c*compressionRate+bump,0,mass*gravity*2.5);
      const targetOffset=clamp(gap,-preload,travel-preload);
      offsets[index]=previous
        ?previous.offset+clamp(targetOffset-previous.offset,-8*dt,8*dt)
        :targetOffset;
      suspensionState[index]={grounded:true,gap,amount,rate:compressionRate,
        offset:offsets[index],pointVz,missTime:0,
        contactHeight:contact.height,contactNormal:contact.normal,
        contactTriangle:contact.triangle,contactKind:contact.kind,
        contactSource:contact.source||''};
    }

    // NFSU2 names front and rear sway-bar tuning. The source lanes are not
    // decoded yet, so this exposes only a multiplier over a conservative bar,
    // while preserving equal-and-opposite axle force and therefore no lift.
    for(const pair of [[0,1],[3,2]]){
      const [left,right]=pair;
      if(!contacts[left]?.contact||!contacts[right]?.contact)continue;
      const axle=wheels[left].front?0:1;
      const bar=(compression[left]-compression[right])*baseK*.16
        *(tuning.rollCoupling??1)*springTune[axle];
      loads[left]=Math.max(0,loads[left]+bar);
      loads[right]=Math.max(0,loads[right]-bar);
    }

    let total=0,pitchMoment=0,rollMoment=0,groundedWheels=0;
    for(let index=0;index<wheels.length;index++){
      const force=loads[index],wheel=wheels[index];
      total+=force;
      pitchMoment+=force*wheel.x;
      rollMoment+=force*wheel.y;
      if(force>1)groundedWheels++;
    }
    const nextVz=vz+(total/mass-gravity)*dt;
    // Keep the signed wheel-force response explicit. The normal +1 setting is
    // the physically correct sign (a raised left contact rolls the body left;
    // an already raised left side is pushed back down). Negative values are a
    // diagnostic inversion, useful for proving rather than guessing about an
    // axis/order error in the decoded wheel layout.
    const contactDamping=groundedWheels>0?1:.04;
    const nextPitchRate=clamp(
      (pitchRate+pitchMoment/inertiaPitch*(tuning.pitchResponse??1)*dt)
        *Math.exp(-2.2*Math.max(0,tuning.pitchDamping??1)*contactDamping*dt),-3,3);
    const nextRollRate=clamp(
      (rollRate+rollMoment/inertiaRoll*(tuning.rollResponse??1)*dt)
        *Math.exp(-2.5*Math.max(0,tuning.rollDamping??1)*contactDamping*dt),-3,3);
    const nextZ=z+nextVz*dt;
    const nextPitch=wrapAngle(pitch+nextPitchRate*dt);
    const nextRoll=wrapAngle(roll+nextRollRate*dt);
    return{
      z:nextZ,vz:nextVz,pitch:nextPitch,roll:nextRoll,
      pitchRate:nextPitchRate,rollRate:nextRollRate,
      grounded:groundedWheels>0,groundedWheels,
      normalLoads:loads,suspensionOffsets:offsets,
      suspensionState,
      launched:Boolean(state.grounded)&&groundedWheels===0,
      landed:!state.grounded&&groundedWheels>0,
    };
  }

  return{wheelbase,chassisFrame,selectStableSurfaceContact,
    wheelReferencePoints,chassisContactPoints,
    resolveChassisGroundContact,automaticDriveControls,step,resolveCollision,
    resetState,suspensionStep};
})();

if(typeof module!=='undefined'&&module.exports)module.exports=PcDriveHandling;

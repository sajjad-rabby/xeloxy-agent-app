/* ============================================================
   XELOXY nano-cube avatar
   ------------------------------------------------------------
   The exact face, rendered as a living hologram:

   1. A displaced portrait surface carries the likeness itself.
      The portrait is sampled for luminance and edges; a
      procedural depth field gives the face volume, and the
      lip-sync / blink / gaze warps run on the GPU so the
      portrait and the cubes stay locked together.

   2. A nano-cube layer of tens of thousands of instanced cubes
      sampled from the same portrait. Face cubes are tiny
      sparkles; hair and body are larger drifting fragments.
      They react to the cursor, to voice energy and to pulses,
      scattering and magnetically reassembling.

   The animation state machine is driven by backend events
   (AppEvent::AvatarState). Nothing cycles at random: every
   transition is caused by a real operation starting, finishing
   or asking for a decision. The mouth is driven by the real
   viseme frames the TTS engine returns.

   createNanoCubeAvatar() returns null when WebGL is unavailable,
   so the caller can keep its 2D canvas fallback.
   ============================================================ */

import * as THREE from "../vendor/three.module.js";
import { EffectComposer } from "../vendor/three/addons/postprocessing/EffectComposer.js";
import { RenderPass } from "../vendor/three/addons/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "../vendor/three/addons/postprocessing/UnrealBloomPass.js";
import { OutputPass } from "../vendor/three/addons/postprocessing/OutputPass.js";

const PORTRAIT_URL = "/assets/avatar/portrait.jpg";

/* ------------------------------------------------------------
   Portrait geometry. The world size matches the image aspect so
   the likeness is never stretched. Landmarks are in image
   coordinates (u, v from the top) and are tuned to this portrait.
   ------------------------------------------------------------ */

const PW = 4.46;
const PH = 5.0;
const CY = 0.1;
const LM = { eyeL: [0.457, 0.324], eyeR: [0.629, 0.343], mouth: [0.5175, 0.473] };
const toW = (u, v) => [ (u - 0.5) * PW, CY + (0.5 - v) * PH ];

const sat = (x) => Math.max(0, Math.min(1, x));
const R = Math.random;

/* Cube budget: adaptive, lowered live if the frame rate drops. */
const isMobile = /Android|iPhone|iPad|Mobi/i.test(navigator.userAgent) || innerWidth < 700;
const DEFAULT_CUBES = isMobile ? 45000 : (navigator.hardwareConcurrency || 4) >= 8 ? 110000 : 80000;
const N_MIN = 25000;

/* The hardware layer decides how many cubes the machine may carry. A budget
   of zero means the CPU-only tier, where the 3D face is not built at all and
   the caller keeps its 2D fallback. */
function resolveCubeBudget(budget) {
  if (budget === undefined || budget === null) return DEFAULT_CUBES;
  const requested = Math.floor(Number(budget));
  if (!Number.isFinite(requested) || requested <= 0) return 0;
  return Math.min(requested, DEFAULT_CUBES);
}

/* Exposure knobs. */
const GAIN = { cubes: 0.45, portrait: 0.9, bloom: 0.22 };

/* ------------------------------------------------------------
   Animation states. Every entry is reached from a real backend
   event; the colour, energy ring speed, gaze bias and head tilt
   all come from the state table.
   ------------------------------------------------------------ */

const EMO = {
  idle:              { c: [0.35, 0.82, 0.78], sp: 1.0, ring: 1.0,  smile: 0.30, gaze: [0, 0],     tilt: 0.00 },
  listening:         { c: [0.35, 1.0, 0.92],  sp: 0.8, ring: 0.7,  smile: 0.40, gaze: [0, 0],     tilt: 0.05 },
  thinking:          { c: [0.45, 0.75, 0.85], sp: 0.5, ring: -0.6, smile: 0.10, gaze: [-0.5, 0.6], tilt: -0.07 },
  speaking:          { c: [0.40, 0.88, 0.82], sp: 1.5, ring: 2.4,  smile: 0.55, gaze: [0, 0],     tilt: 0.00 },
  executing:         { c: [0.30, 0.95, 0.85], sp: 1.8, ring: 1.6,  smile: 0.20, gaze: [0.4, 0.2], tilt: 0.03 },
  awaiting_approval: { c: [1.0, 0.72, 0.25], sp: 0.6, ring: 0.3,  smile: 0.05, gaze: [0, 0.3],   tilt: 0.08 },
  success:           { c: [0.35, 1.0, 0.75], sp: 1.3, ring: 1.8,  smile: 1.00, gaze: [0, 0],     tilt: 0.06 },
  error:             { c: [1.0, 0.35, 0.40], sp: 0.9, ring: -1.2, smile: 0.00, gaze: [0, -0.4],  tilt: -0.10 },
};

/* ------------------------------------------------------------
   Factory
   ------------------------------------------------------------ */

/* A handle with the same shape as the 3D avatar, for the times the 3D
   path cannot run. The face is never silently missing: the reason
   travels with the handle and is logged, because a swallowed WebGL
   failure is exactly what left the stage blank. */
export function createFallbackAvatar(reason = "the 3D avatar is unavailable") {
  console.warn("[xeloxy]", reason);
  return {
    mode: "fallback",
    error: reason,
    setState() {},
    setMouth() {},
    blink() {},
    gaze() {},
    pulse() {},
    stats: () => ({
      ready: false,
      error: reason,
      cubes: 0,
      total: 0,
      fps: 0,
      state: "idle",
      dpr: 1,
      reduced: false,
    }),
    dispose() {},
  };
}

export function createNanoCubeAvatar(options = {}) {
  const canvas = options.canvas;
  const container = options.container || canvas?.parentElement;
  if (!canvas || !container) return createFallbackAvatar("the avatar canvas is missing");

  /* The hardware layer owns the cube budget. */
  const N0 = resolveCubeBudget(options.cubeBudget);
  if (N0 <= 0) return createFallbackAvatar("the hardware layer allows no cubes on this machine");

  let renderer;
  try {
    renderer = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: "high-performance" });
  } catch (err) {
    return createFallbackAvatar(`WebGL could not start: ${err?.message || err}`);
  }
  if (!renderer.getContext()) return createFallbackAvatar("WebGL started without a drawing context");
  renderer.setPixelRatio(Math.min(devicePixelRatio || 1, isMobile ? 1.5 : 2));

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(34, 1, 0.1, 100);

  /* Vertical gradient backdrop, generated locally. */
  {
    const c = document.createElement("canvas");
    c.width = 2; c.height = 512;
    const x = c.getContext("2d");
    const g = x.createLinearGradient(0, 0, 0, 512);
    g.addColorStop(0, "#04191c");
    g.addColorStop(0.5, "#0a3a3a");
    g.addColorStop(1, "#021214");
    x.fillStyle = g;
    x.fillRect(0, 0, 2, 512);
    const t = new THREE.CanvasTexture(c);
    t.colorSpace = THREE.SRGBColorSpace;
    scene.background = t;
  }

  const composer = new EffectComposer(renderer);
  composer.addPass(new RenderPass(scene, camera));
  const bloom = new UnrealBloomPass(new THREE.Vector2(innerWidth, innerHeight), GAIN.bloom, 0.5, 0.9);
  composer.addPass(bloom);
  composer.addPass(new OutputPass());

  const AD = THREE.AdditiveBlending;
  const glowMat = (c, o = 1) => new THREE.MeshBasicMaterial({
    color: c, transparent: true, opacity: o, blending: AD, depthWrite: false, side: THREE.DoubleSide,
  });
  const radialTex = (a, b) => {
    const c = document.createElement("canvas");
    c.width = c.height = 256;
    const x = c.getContext("2d");
    const g = x.createRadialGradient(128, 128, 0, 128, 128, 128);
    g.addColorStop(0, a);
    g.addColorStop(1, b);
    x.fillStyle = g;
    x.fillRect(0, 0, 256, 256);
    return new THREE.CanvasTexture(c);
  };

  /* ----------------------------------------------------------
     Holographic platform: concentric light rings + light beam
     ---------------------------------------------------------- */

  const plat = new THREE.Group();
  plat.position.y = -2.05;
  scene.add(plat);
  const base = new THREE.Mesh(
    new THREE.CylinderGeometry(2.7, 2.9, 0.15, 64),
    new THREE.MeshBasicMaterial({ color: 0x062a2a }),
  );
  base.position.y = -0.1;
  plat.add(base);
  const pRings = [
    [0.9, 1.0, 0x5ad1c8], [1.25, 1.29, 0x8fe9dd], [1.6, 1.63, 0x38b8ae],
    [1.95, 2.0, 0xa8f0e6], [2.35, 2.38, 0x38b8ae], [2.7, 2.75, 0x5ad1c8],
  ].map(([a, b, c]) => {
    const m = new THREE.Mesh(new THREE.RingGeometry(a, b, 96), glowMat(c, 0.9));
    m.rotation.x = -Math.PI / 2;
    plat.add(m);
    return m;
  });
  const disc = new THREE.Mesh(
    new THREE.CircleGeometry(2.9, 64),
    new THREE.MeshBasicMaterial({
      map: radialTex("rgba(90,209,200,.8)", "rgba(20,90,85,0)"),
      transparent: true, blending: AD, depthWrite: false,
    }),
  );
  disc.rotation.x = -Math.PI / 2;
  disc.position.y = 0.01;
  plat.add(disc);
  const beam = new THREE.Mesh(
    new THREE.CylinderGeometry(1.3, 2.3, 4.6, 48, 1, true),
    new THREE.ShaderMaterial({
      transparent: true, blending: AD, depthWrite: false, side: THREE.DoubleSide,
      vertexShader: "varying vec2 vUv;void main(){vUv=uv;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}",
      fragmentShader: "varying vec2 vUv;void main(){float a=pow(1.-vUv.y,2.)*.16;gl_FragColor=vec4(.35,.82,.78,a);}",
    }),
  );
  beam.position.y = 2.3;
  plat.add(beam);

  /* Orbiting energy rings around the body. */
  const orbs = [
    [1.95, 0.3, 0, 0.5], [2.25, -0.5, 0.4, -0.35], [2.55, 0.9, -0.3, 0.25],
  ].map(([r, rx, rz, s]) => {
    const m = new THREE.Mesh(new THREE.TorusGeometry(r, 0.008, 6, 180), glowMat(0x5ad1c8, 0.85));
    m.position.y = -0.9;
    m.rotation.set(Math.PI / 2 + rx * 0.3, 0, rz);
    m.userData = { s, rx, rz };
    scene.add(m);
    return m;
  });

  /* Room: pillars, floor grid and back-glow.
     The distant planet and the vertical light strips were removed: both read
     as a stray sphere and a stray vertical line behind the face, which
     competed with the avatar instead of supporting it. The face, the
     platform and the grid are untouched. */
  for (const s of [-1, 1]) {
    const p = new THREE.Mesh(new THREE.BoxGeometry(0.3, 10, 0.3), new THREE.MeshBasicMaterial({ color: 0x0d3a38 }));
    p.position.set(s * 6.2, 0.5, -6);
    scene.add(p);
  }
  const grid = new THREE.GridHelper(60, 60, 0x2a9d94, 0x0d3a38);
  grid.position.y = -2.15;
  grid.material.transparent = true;
  grid.material.opacity = 0.4;
  scene.add(grid);
  const backGlow = new THREE.Mesh(
    new THREE.PlaneGeometry(14, 14),
    new THREE.MeshBasicMaterial({
      map: radialTex("rgba(90,209,200,.3)", "rgba(10,60,58,0)"),
      transparent: true, blending: AD, depthWrite: false,
    }),
  );
  backGlow.position.set(0, 0.3, -4);
  scene.add(backGlow);

  /* Floating translucent cubes + light dust. */
  const FC = 150;
  const fcubes = new THREE.InstancedMesh(
    new THREE.BoxGeometry(0.1, 0.1, 0.1),
    new THREE.MeshBasicMaterial({ transparent: true, opacity: 0.3, blending: AD, depthWrite: false }),
    FC,
  );
  const fdata = [...Array(FC)].map(() => ({
    a: R() * 6.28, r: 2.2 + R() * 4.5, y: -1.8 + R() * 5, s: 0.3 + R() * 1.2, z: R() * 6.28, k: 0.3 + R() * 1.5,
  }));
  const fcols = [0x5ad1c8, 0x8fe9dd, 0x38b8ae, 0xa8f0e6];
  fdata.forEach((_, i) => fcubes.setColorAt(i, new THREE.Color(fcols[i % 4])));
  scene.add(fcubes);
  const dust = (() => {
    const n = 1800;
    const a = new Float32Array(n * 3);
    for (let i = 0; i < n; i++) a.set([(R() - 0.5) * 18, (R() - 0.5) * 9, -4 + R() * 8], i * 3);
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(a, 3));
    const p = new THREE.Points(g, new THREE.PointsMaterial({
      color: 0xa8e8df, size: 0.035, transparent: true, opacity: 0.7, blending: AD, depthWrite: false,
    }));
    scene.add(p);
    return p;
  })();

  /* ----------------------------------------------------------
     Shared GLSL: head rotation, depth field, lip-sync warp and
     cursor scatter. Used by the portrait surface AND the cubes
     so they stay locked together.
     ---------------------------------------------------------- */

  const SHARED = /* glsl */ `
uniform sampler2D uTex;
uniform float uTime,uSpeed,uBreath,uMouth,uBlink,uGlitch,uPulse,uRoll,uSizeK,uMouthWide,uMouthRound;
uniform vec2 uLook,uHead;
uniform vec3 uEmo,uEyeL,uEyeR,uMouthP,uPulseO;
uniform vec4 uTrail[6];
const float PW=${PW.toFixed(3)},PH=${PH.toFixed(3)},CY=${CY.toFixed(3)};
float h(float n){return fract(sin(n*127.1+.5)*43758.5453);}
float q(float x){return x*x;}
vec3 headRot(vec3 p){
  float hw=smoothstep(-.85,-.1,p.y);vec3 pv=vec3(0.,-.55,0.),r=p-pv;
  float a=uHead.x*hw,c=cos(a),s=sin(a);r=vec3(r.x*c+r.z*s,r.y,-r.x*s+r.z*c);
  a=uHead.y*hw;c=cos(a);s=sin(a);r=vec3(r.x,r.y*c-r.z*s,r.y*s+r.z*c);
  a=uRoll*hw;c=cos(a);s=sin(a);r=vec3(r.x*c-r.y*s,r.x*s+r.y*c,r.z);return r+pv;}
float dW(vec2 t){
  float face=sqrt(max(0.,1.-(q((t.x-.52)/.2)+q((t.y-.37)/.21))))*.62;
  float nose=.2*exp(-(q((t.x-.525)/.035)+q((t.y-.41)/.07)));
  float ch=.06*(exp(-(q((t.x-.43)/.05)+q((t.y-.42)/.06)))+exp(-(q((t.x-.62)/.05)+q((t.y-.42)/.06))));
  float head=sqrt(max(0.,1.-(q((t.x-.5)/.36)+q((t.y-.3)/.32))))*.38;
  float body=sqrt(max(0.,1.-q((t.x-.5)/.47)))*.42*clamp((t.y-.5)/.12,0.,1.);
  float neck=sqrt(max(0.,1.-q((t.x-.52)/.13)))*.3*clamp((t.y-.45)/.1,0.,1.);
  return max(max(face+nose+ch,head),max(body,neck))-.1;}
vec2 mouthWarp(vec2 w){
  float H=uMouth*.24,dx=w.x-uMouthP.x,dy=uMouthP.y-w.y;if(dy<=0.)return vec2(0.);
  float sx=1.+uMouthWide*.5-uMouthRound*.45;
  float wx=1.-smoothstep(.15*sx,.42*sx,abs(dx)),fy=1.-smoothstep(.18,.8,dy),ew=sqrt(max(0.,1.-q(dx/.33)));
  return vec2(H*wx*fy,H*ew);}
vec3 scatter(vec2 p,float k){
  vec2 push=vec2(0.);float f=0.;
  for(int i=0;i<6;i++){vec4 t=uTrail[i];if(t.w>.01){vec2 dv=p-t.xy;float d=length(dv),ff=smoothstep(.8,0.,d)*t.w*k;vec2 dr=dv/(d+.001);push+=dr*ff*.9+vec2(-dr.y,dr.x)*ff*.6;f+=ff;}}
  return vec3(push,f);}
`;

  const VS_P = SHARED + /* glsl */ `
varying vec2 vW;varying float vPls,vF;
void main(){
  vec3 p=position;vW=p.xy;vec2 t=vec2(uv.x,1.-uv.y);
  p.z=dW(t)+(dot(texture2D(uTex,uv).rgb,vec3(.3,.6,.1))-.25)*.05;
  p.y+=uBreath*.012;
  vec3 sc=scatter(p.xy,1.);vF=sc.z;p.xy+=sc.xy*.5;p.z+=sc.z*.3;
  float wv=0.;if(uPulse>=0.){wv=exp(-q((distance(p.xy,uPulseO.xy)-uPulse*5.)*1.4))*exp(-uPulse*.8);}
  p.z+=wv*.35;vPls=wv;
  gl_Position=projectionMatrix*modelViewMatrix*vec4(headRot(p),1.);}`;

  const FS_P = SHARED + /* glsl */ `
varying vec2 vW;varying float vPls,vF;
vec2 tcw(vec2 w){return vec2(w.x/PW+.5,.5+(w.y-CY)/PH);}
vec2 eyeWarp(vec2 w,vec2 e,inout float g){
  vec2 d=w-e;float im=1.-smoothstep(.05,.2,length(d));g+=im;w-=uLook*vec2(.07,.045)*im;
  float em=1.-smoothstep(.5,1.,length(d/vec2(.36,.19))),yc=e.y+.07;
  w.y=yc+(w.y-yc)/(1.+uBlink*em*18.);return w;}
void main(){
  vec2 w=vW;float g=0.;
  if(uGlitch>.001){float band=floor((w.y+uTime*2.)*14.),on=step(.55,h(band+floor(uTime*20.)));w.x+=(h(band)-.5)*.5*uGlitch*on;}
  w=eyeWarp(w,uEyeL.xy,g);w=eyeWarp(w,uEyeR.xy,g);
  vec2 mw=mouthWarp(w);float dm=uMouthP.y-w.y;bool inM=dm>0.&&dm<mw.y&&mw.y>.006;w.y+=mw.x;
  vec2 tc=tcw(w);float sp=uGlitch*.02;
  vec3 col=vec3(texture2D(uTex,tc+vec2(sp,0.)).r,texture2D(uTex,tc).g,texture2D(uTex,tc-vec2(sp,0.)).b);
  vec2 tt=vec2(tc.x,1.-tc.y);
  float lum=max(max(col.r,col.g),col.b),a=smoothstep(.06,.26,lum);
  a*=smoothstep(0.,.07,tt.x)*(1.-smoothstep(.93,1.,tt.x))*(1.-smoothstep(.76,.93,tt.y))*smoothstep(0.,.03,tt.y);
  if(inM){float t=dm/mw.y;col=mix(vec3(.7,.72,.8),vec3(.1,.012,.09),smoothstep(.12,.4,t));col=mix(col,vec3(.5,.1,.3),smoothstep(.55,.95,t)*.8);col+=uEmo*.04;a=1.;}
  float fr=q((tt.x-.52)/.19)+q((tt.y-.37)/.2);
  col+=uEmo*(.05*(1.-smoothstep(.3,1.,fr))+g*.3*(.25+lum));
  col+=vec3(.15,.4,1.)*.3*pow(.5+.5*sin(vW.y*7.-uTime*1.4),12.);
  col+=vPls*vec3(.4,.7,1.);
  col*=.95+.05*sin(gl_FragCoord.y*1.6);
  vec2 cell=floor(tc*vec2(110.,130.));
  if(vF>.02&&h(cell.x*7.+cell.y*13.)<vF*1.3)discard;
  if(uGlitch>.02&&h(cell.x*3.+cell.y*5.+floor(uTime*12.))<uGlitch*.6)discard;
  col=1.-exp(-col*1.620);
  gl_FragColor=vec4(col,a);}`;

  const VS_C = SHARED + /* glsl */ `
attribute vec3 aRest,aColor;attribute vec4 aData;
varying vec3 vC,vN,vV;varying float vG;
vec3 rod(vec3 v,vec3 k,float a){float c=cos(a),s=sin(a);return v*c+cross(k,v)*s+k*dot(k,v)*(1.-c);}
void main(){
  float size=aData.x*uSizeK,kind=aData.y,seed=aData.z,glow=0.;
  vec3 p=aRest,col=aColor*(aData.x>.025?.7:1.);
  bool face=kind<.5,hair=kind>.5&&kind<1.5,body=kind>1.5&&kind<2.5,fl=kind>2.5;
  p.y+=uBreath*.012;
  if(hair){float t=uTime*uSpeed;p+=vec3(sin(t*.5+seed*40.),cos(t*.42+seed*23.),sin(t*.35+seed*17.))*.07*(.4+h(seed*3.));col=mix(col,uEmo*1.3,.15);}
  if(face){
    vec2 mw=mouthWarp(p.xy);float dm=uMouthP.y-p.y;
    if(dm>0.&&dm<mw.y&&mw.y>.006)size=0.;p.y-=mw.x;
    glow+=uMouth*.9*(1.-smoothstep(.1,.5,length((p.xy-uMouthP.xy)*vec2(1.,1.6))));
    vec3 e=p.x<uMouthP.x?uEyeL:uEyeR;float em=1.-smoothstep(.5,1.,length((p.xy-e.xy)/vec2(.36,.19)));
    p.y=mix(p.y,e.y+.07,uBlink*em*.9);size*=1.-.6*uBlink*em;}
  float dis=smoothstep(-1.2,-2.0,p.y);
  if(dis>0.&&!fl){p+=vec3(h(seed*2.)-.5,-h(seed*4.)*.8+.2*sin(uTime+seed*30.),h(seed*6.)-.5)*dis*.7;size*=step(dis*.85,h(seed*9.))*(1.-dis*.5);glow+=dis*.5;}
  if(fl){float cy=fract(uTime*.06*uSpeed+seed*7.);p.y=mix(-2.35,-1.0,cy);p.x+=sin(uTime*.6+seed*50.)*.25;size*=sin(3.14159*cy);glow+=.7;}
  vec3 sc=scatter(p.xy,.5+h(seed*11.));p.xy+=sc.xy*1.2;p.z+=sc.z*(h(seed*7.)-.3);glow+=sc.z*.8;size*=1.+sc.z*.6;
  if(uPulse>=0.){float d=distance(p.xy,uPulseO.xy),wv=exp(-q((d-uPulse*5.)*1.4))*exp(-uPulse*.8);p+=normalize(p-uPulseO+vec3(0.,0.,.001))*wv*.3;glow+=wv*2.;}
  if(uGlitch>.001){float band=floor((p.y+uTime*3.)*9.),on=step(.6,h(band+floor(uTime*18.)));p.x+=(h(band)-.5)*.6*uGlitch*on;
    vec3 dir=normalize(vec3(h(seed*3.)-.5,h(seed*5.)-.5,h(seed*7.)-.5)+.001);p+=dir*uGlitch*1.6*h(seed*13.);size*=1.-uGlitch*.6;glow+=uGlitch*1.2*on;}
  p=headRot(p);
  vec3 ax=normalize(vec3(h(seed*2.)-.5,h(seed*4.)-.5,h(seed*6.)-.5)+.001);
  float ang=(hair||fl||dis>.05)?seed*6.28+uTime*(.3+h(seed*8.))*uSpeed:0.;
  vec3 lp=rod(position*size,ax,ang),nn=rod(normal,ax,ang);
  vec4 mv=modelViewMatrix*vec4(p+lp,1.);
  vN=normalMatrix*nn;vV=-mv.xyz;vC=pow(col,vec3(2.2));
  glow+=.12*pow(.5+.5*sin(p.y*20.-uTime*2.2),8.);
  vG=glow;gl_Position=projectionMatrix*mv;}`;

  const FS_C = /* glsl */ `
varying vec3 vC,vN,vV;varying float vG;
void main(){
  vec3 n=normalize(vN),v=normalize(vV);
  float rim=pow(1.-abs(dot(n,v)),2.),lit=.5+.5*max(dot(n,normalize(vec3(.3,.6,.8))),0.);
  vec3 c=(vC*lit*(1.+vG*1.5)+vec3(.3,.6,1.)*rim*.2*(1.+vG))*${GAIN.cubes.toFixed(3)};
  gl_FragColor=vec4(c,.85);}`;

  /* ----------------------------------------------------------
     State
     ---------------------------------------------------------- */

  const U = {
    uTex: { value: null }, uTime: { value: 0 }, uSpeed: { value: 1 }, uBreath: { value: 0 },
    uMouth: { value: 0 }, uBlink: { value: 0 }, uGlitch: { value: 0 }, uPulse: { value: -1 },
    uRoll: { value: 0 }, uSizeK: { value: 1 }, uMouthWide: { value: 0 }, uMouthRound: { value: 0 },
    uLook: { value: new THREE.Vector2() }, uHead: { value: new THREE.Vector2() },
    uEmo: { value: new THREE.Vector3(...EMO.idle.c) },
    uEyeL: { value: new THREE.Vector3(...toW(...LM.eyeL), 0) },
    uEyeR: { value: new THREE.Vector3(...toW(...LM.eyeR), 0) },
    uMouthP: { value: new THREE.Vector3(...toW(...LM.mouth), 0) },
    uPulseO: { value: new THREE.Vector3() },
    uTrail: { value: [...Array(6)].map(() => new THREE.Vector4(0, 0, 0, 0)) },
  };

  const S = {
    emo: "idle", look: new THREE.Vector2(), lookT: new THREE.Vector2(), eye: new THREE.Vector2(),
    cam: new THREE.Vector2(), mouth: 0, mouthTarget: 0, mouthWide: 0, mouthRound: 0, mouthExternal: false,
    speaking: false, mic: false, blink: -1, nextBlink: 2, glitch: 0, pulse: -1, nod: 0,
    ptrW: new THREE.Vector3(0, 0, 0.45), ptrOn: 0, lastMove: 0, tf: 0, speed: 1, ring: 1, tilt: 0,
    emoT: new THREE.Vector3(...EMO.idle.c), ringPhase: 0,
  };
  const emoC = new THREE.Color();

  let stateName = "idle";
  let returnTimer = null;
  function setState(name) {
    if (!EMO[name]) name = "idle";
    stateName = name;
    S.emo = name;
    S.emoT.set(...EMO[name].c);
    if (returnTimer) clearTimeout(returnTimer);
    returnTimer = null;
    // Completion states are transient: they settle back to idle, and any
    // new backend event overrides them immediately.
    if (name === "success") returnTimer = setTimeout(() => setState("idle"), 2600);
    else if (name === "error") returnTimer = setTimeout(() => setState("idle"), 3400);
  }

  /* Mouth, driven by the real viseme frames from the TTS engine. */
  function setMouth(openness, viseme) {
    S.mouthTarget = sat(Number(openness) || 0);
    S.mouthWide = viseme === "wide" ? 1 : viseme === "narrow" ? 0.5 : 0;
    S.mouthRound = viseme === "round" ? 1 : 0;
    S.mouthExternal = true;
  }

  function forceBlink() {
    if (S.blink < 0) S.blink = 0;
  }
  function setGaze(x, y) {
    S.lookT.set(sat2(x), sat2(y));
    S.lastMove = performance.now();
  }
  const sat2 = (v) => Math.max(-1, Math.min(1, Number(v) || 0));
  function pulseAt(x, y) {
    U.uPulseO.value.set(Number(x) || 0, Number(y) || 0, 0);
    S.pulse = 0;
    S.glitch = 1;
  }

  /* ----------------------------------------------------------
     Build the avatar from the portrait
     ---------------------------------------------------------- */

  let mesh = null;
  let plane = null;
  let ready = false;
  let buildError = null;

  const loadImg = (src) => new Promise((res, rej) => {
    const i = new Image();
    i.onload = () => res(i);
    i.onerror = () => rej(new Error("portrait failed to load"));
    i.src = src;
  });

  /* Procedural depth, matching dW() in GLSL. */
  function depth(u, v) {
    const g = (x, y, sx, sy) => Math.exp(-((x / sx) ** 2 + (y / sy) ** 2));
    const sq = Math.sqrt;
    const face = sq(Math.max(0, 1 - (((u - 0.52) / 0.2) ** 2 + ((v - 0.37) / 0.21) ** 2))) * 0.62;
    const nose = 0.2 * g(u - 0.525, v - 0.41, 0.035, 0.07);
    const ch = 0.06 * (g(u - 0.43, v - 0.42, 0.05, 0.06) + g(u - 0.62, v - 0.42, 0.05, 0.06));
    const head = sq(Math.max(0, 1 - (((u - 0.5) / 0.36) ** 2 + ((v - 0.3) / 0.32) ** 2))) * 0.38;
    const body = sq(Math.max(0, 1 - ((u - 0.5) / 0.47) ** 2)) * 0.42 * sat((v - 0.5) / 0.12);
    const neck = sq(Math.max(0, 1 - ((u - 0.52) / 0.13) ** 2)) * 0.3 * sat((v - 0.45) / 0.1);
    return Math.max(face + nose + ch, head, body, neck) - 0.1;
  }

  /* Cube placement: luminance + Sobel edges of the portrait decide
     density; face = tiny sparkles, hair/body = larger fragments. */
  function sampleCubes(img, N) {
    const W = 315, H = 353;
    const c = document.createElement("canvas");
    c.width = W; c.height = H;
    const x = c.getContext("2d", { willReadFrequently: true });
    x.drawImage(img, 0, 0, W, H);
    const d = x.getImageData(0, 0, W, H).data;
    const L = new Float32Array(W * H);
    for (let i = 0; i < W * H; i++) L[i] = (0.299 * d[i * 4] + 0.587 * d[i * 4 + 1] + 0.114 * d[i * 4 + 2]) / 255;
    const cand = [], cum = [];
    let tot = 0;
    for (let j = 1; j < H - 1; j++) {
      for (let i = 1; i < W - 1; i++) {
        const u = (i + 0.5) / W, v = (j + 0.5) / H, k = j * W + i;
        const l = L[k];
        const e = Math.min(1, Math.hypot(L[k + 1] - L[k - 1], L[k + W] - L[k - W]) * 3);
        const rr = ((u - 0.52) / 0.2) ** 2 + ((v - 0.365) / 0.215) ** 2;
        const w = rr < 1 ? (l > 0.25 ? 0.25 * l * l + e * 0.6 : 0) : (l > 0.1 ? Math.pow(l, 1.5) * 1.2 + e * 3.5 : 0);
        if (w <= 0) continue;
        tot += w;
        cand.push(k);
        cum.push(tot);
      }
    }
    const rest = new Float32Array(N * 3), data = new Float32Array(N * 4), col = new Float32Array(N * 3);
    const pal = [[0.2, 0.9, 1], [0.6, 0.3, 1], [1, 0.3, 0.9]];
    for (let n = 0; n < N; n++) {
      let X, Y, Z, S_, kind, c3;
      const q0 = R();
      if (R() < 0.06) {
        kind = 3;
        X = (R() - 0.5) * 3.6; Y = -2.1; Z = (R() - 0.5) * 1.5;
        S_ = 0.02 + 0.03 * q0;
        c3 = pal[n % 3];
      } else {
        let a = 0, b = cum.length - 1;
        const t = R() * tot;
        while (a < b) { const m = (a + b) >> 1; cum[m] < t ? (a = m + 1) : (b = m); }
        const k = cand[a], i = k % W, j = (k / W) | 0;
        const u = (i + R()) / W, v = (j + R()) / H;
        const rr = ((u - 0.52) / 0.2) ** 2 + ((v - 0.365) / 0.215) ** 2;
        [X, Y] = toW(u, v);
        const dz = depth(u, v);
        if (rr < 1) { kind = 0; Z = dz + 0.015 + R() * 0.03; S_ = 0.006 + 0.004 * q0; }
        else if (v < 0.52) { kind = 1; Z = dz + 0.05 + (R() - 0.35) * 0.6; S_ = R() < 0.06 ? 0.03 + 0.05 * q0 : 0.01 + 0.008 * q0; }
        else { kind = 2; Z = dz + 0.04 + R() * 0.14; S_ = R() < 0.06 ? 0.028 + 0.035 * q0 : 0.01 + 0.008 * q0; }
        let r = d[k * 4] / 255, g = d[k * 4 + 1] / 255, bl = d[k * 4 + 2] / 255;
        const m = (r + g + bl) / 3;
        const br = (kind === 0 ? 1 : 1.15) * (0.85 + 0.4 * R());
        r = m + (r - m) * 1.3; g = m + (g - m) * 1.3; bl = m + (bl - m) * 1.3;
        const tint = kind === 1 ? [0.5, 0.3, 1] : kind === 2 ? [0.3, 0.55, 1] : null;
        const wt = 0.25;
        c3 = [r, g, bl].map((v_, z) => sat((tint ? v_ * (1 - wt) + tint[z] * wt : v_) * br));
      }
      rest.set([X, Y, Z], n * 3);
      data.set([S_, kind, R(), 0], n * 4);
      col.set(c3, n * 3);
    }
    return { rest, data, col };
  }

  const setDensity = (n) => {
    if (!mesh) return;
    mesh.count = n;
    U.uSizeK.value = Math.sqrt(N0 / n);
  };

  async function build() {
    const img = await loadImg(PORTRAIT_URL);
    const tex = new THREE.Texture(img);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = renderer.capabilities.getMaxAnisotropy();
    tex.needsUpdate = true;
    U.uTex.value = tex;

    /* 1) The portrait itself: displaced, animated hologram surface. */
    const pg = new THREE.PlaneGeometry(PW, PH, 170, 214);
    pg.translate(0, CY, 0);
    plane = new THREE.Mesh(pg, new THREE.ShaderMaterial({
      uniforms: U, vertexShader: VS_P, fragmentShader: FS_P,
      transparent: true, blending: AD, depthWrite: false, side: THREE.DoubleSide,
    }));
    plane.frustumCulled = false;
    scene.add(plane);

    /* 2) The nano-cube layer: instanced cubes sampled from the image. */
    const P = sampleCubes(img, N0);
    const geo = new THREE.BoxGeometry(1, 1, 1);
    geo.setAttribute("aRest", new THREE.InstancedBufferAttribute(P.rest, 3));
    geo.setAttribute("aData", new THREE.InstancedBufferAttribute(P.data, 4));
    geo.setAttribute("aColor", new THREE.InstancedBufferAttribute(P.col, 3));
    mesh = new THREE.InstancedMesh(geo, new THREE.ShaderMaterial({
      uniforms: U, vertexShader: VS_C, fragmentShader: FS_C,
      transparent: true, blending: AD, depthWrite: false,
    }), N0);
    mesh.frustumCulled = false;
    scene.add(mesh);
    setDensity(N0);
    ready = true;
    /* Materialise: one glitch burst that decays into the stable face. */
    S.glitch = 1;
  }

  /* ----------------------------------------------------------
     Pointer / camera
     ---------------------------------------------------------- */

  const ray = new THREE.Raycaster();
  const plane0 = new THREE.Plane(new THREE.Vector3(0, 0, 1), -0.45);
  const ndc = new THREE.Vector2();
  function setPtr(e) {
    const rect = canvas.getBoundingClientRect();
    const px = (e.clientX - rect.left) / Math.max(1, rect.width);
    const py = (e.clientY - rect.top) / Math.max(1, rect.height);
    ndc.set(px * 2 - 1, -(py * 2 - 1));
    S.lookT.copy(ndc);
    ray.setFromCamera(ndc, camera);
    ray.ray.intersectPlane(plane0, S.ptrW);
    S.lastMove = performance.now();
    S.ptrOn = 1;
  }
  const onPointerMove = (e) => setPtr(e);
  const onPointerDown = (e) => { setPtr(e); pulseAt(S.ptrW.x, S.ptrW.y); };
  const onPointerLeave = () => { S.ptrOn = 0; };
  canvas.addEventListener("pointermove", onPointerMove);
  canvas.addEventListener("pointerdown", onPointerDown);
  canvas.addEventListener("pointerleave", onPointerLeave);

  /* ----------------------------------------------------------
     Quality / lifecycle
     ---------------------------------------------------------- */

  const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
  let reduced = mq.matches;
  const onMotionChange = (e) => { reduced = e.matches; };
  mq.addEventListener?.("change", onMotionChange);

  let frames = 0, accT = 0, fps = 60, fpsClock = 0;
  function adapt(dt) {
    accT += dt;
    frames += 1;
    fpsClock += dt;
    if (fpsClock >= 0.5) {
      fps = frames / accT;
      frames = 0; accT = 0; fpsClock = 0;
      if (!reduced && fps < 42 && mesh && mesh.count > N_MIN) {
        setDensity(Math.max(N_MIN, (mesh.count * 0.82) | 0));
      } else if (!reduced && fps > 56 && mesh && mesh.count < N0) {
        setDensity(Math.min(N0, (mesh.count * 1.12) | 0));
      }
    }
  }

  function resize() {
    const w = container.clientWidth || canvas.clientWidth;
    const hgt = container.clientHeight || canvas.clientHeight;
    if (!w || !hgt) return;
    renderer.setSize(w, hgt, false);
    composer.setSize(w, hgt);
    bloom.resolution.set(w, hgt);
    camera.aspect = w / hgt;
    camera.updateProjectionMatrix();
  }
  resize();
  window.addEventListener("resize", resize);
  let resizeObserver = null;
  if ("ResizeObserver" in window) {
    resizeObserver = new ResizeObserver(resize);
    resizeObserver.observe(container);
  }

  /* ----------------------------------------------------------
     Main loop
     ---------------------------------------------------------- */

  let running = false;
  let rafId = 0;
  let last = performance.now();
  let lastRender = 0;
  const dummy = new THREE.Object3D();

  function frameCap() {
    return 1000 / (reduced ? 30 : 60);
  }

  function loop(now) {
    if (!running) return;
    rafId = requestAnimationFrame(loop);
    if (now - lastRender < frameCap() - 1) return;
    const dt = Math.min(0.05, (now - lastRender) / 1000 || 0.016);
    lastRender = now;
    last = now;
    if (!ready) return;

    const t = now / 1000;
    const k = Math.min(1, dt * 6);
    const E = EMO[S.emo];

    // gaze: pointer when it moves, otherwise a slow idle wander
    if (now - S.lastMove > 4000) S.lookT.set(Math.sin(t * 0.4) * 0.35, Math.sin(t * 0.31) * 0.2);
    S.look.lerp(S.lookT, Math.min(1, dt * 3.5));
    S.eye.lerp(S.lookT, Math.min(1, dt * 10));
    S.nod = Math.max(0, S.nod - dt / 1.2);
    const nodAng = Math.sin((1 - S.nod) * Math.PI * 2) * 0.12 * S.nod;
    const live = reduced ? 0 : 1;
    U.uHead.value.set(
      S.look.x * 0.28 + Math.sin(t * 0.5) * 0.03 * live,
      -S.look.y * 0.18 + nodAng + Math.sin(t * 0.7) * 0.015 * live,
    );
    S.tilt += (E.tilt - S.tilt) * k;
    U.uRoll.value = S.tilt + Math.sin(t * 0.4) * 0.02 * live;
    U.uLook.value.set(
      THREE.MathUtils.clamp(S.eye.x + E.gaze[0], -1, 1),
      THREE.MathUtils.clamp(S.eye.y + E.gaze[1], -1, 1),
    );
    U.uBreath.value = Math.sin(t * 1.25) * live;

    // blink
    if (S.blink < 0 && t > S.nextBlink) S.blink = 0;
    if (S.blink >= 0) {
      S.blink += dt / 0.18;
      U.uBlink.value = Math.sin(Math.min(S.blink, 1) * Math.PI);
      if (S.blink >= 1) {
        S.blink = -1;
        U.uBlink.value = 0;
        S.nextBlink = t + 2 + R() * 4;
      }
    }

    // mouth: real viseme frames when driven externally, otherwise
    // live microphone amplitude
    let mt = 0;
    if (S.mouthExternal) {
      mt = S.mouthTarget;
    }
    S.mouth += (mt - S.mouth) * Math.min(1, dt * (mt > S.mouth ? 30 : 20));
    U.uMouth.value = S.mouth;
    U.uMouthWide.value += (S.mouthWide - U.uMouthWide.value) * Math.min(1, dt * 20);
    U.uMouthRound.value += (S.mouthRound - U.uMouthRound.value) * Math.min(1, dt * 20);

    // emotion colour, energy ring speed
    U.uEmo.value.lerp(S.emoT, Math.min(1, dt * 3));
    S.speed += (E.sp - S.speed) * k;
    S.ring += (E.ring - S.ring) * k;
    U.uSpeed.value = S.speed;
    U.uTime.value = t;
    S.glitch = Math.max(0, S.glitch - dt * 1.1);
    U.uGlitch.value = S.glitch * S.glitch;
    if (S.pulse >= 0) {
      S.pulse += dt;
      if (S.pulse > 2.5) S.pulse = -1;
    }
    U.uPulse.value = S.pulse;

    // cursor trail: scatter then magnetic reassembly
    S.tf += 1;
    U.uTrail.value.forEach((v) => { v.w *= 0.93; });
    if (S.tf % 3 === 0) U.uTrail.value[(S.tf / 3 | 0) % 6].set(S.ptrW.x, S.ptrW.y, S.ptrW.z, S.ptrOn);

    // limited orbit / parallax
    S.cam.lerp(S.lookT, Math.min(1, dt * 2));
    const rad = Math.max(10.8, 3.4 / (0.3057 * camera.aspect));
    const az = S.cam.x * 0.3;
    camera.position.set(Math.sin(az) * rad, 0.2 + S.cam.y * 0.3, Math.cos(az) * rad);
    camera.lookAt(0, -0.1, 0);

    S.ringPhase += dt * S.ring;
    emoC.setRGB(U.uEmo.value.x, U.uEmo.value.y, U.uEmo.value.z);
    orbs.forEach((o, i) => {
      o.rotation.y = S.ringPhase * o.userData.s * 2 + i;
      o.rotation.x = Math.PI / 2 + o.userData.rx * 0.3 + Math.sin(t * 0.3 + i) * 0.05 * live;
      o.material.color.set(0x5ad1c8).lerp(emoC, 0.55);
      o.material.opacity = 0.6 + 0.3 * Math.sin(t * 2 + i);
    });
    pRings.forEach((r, i) => {
      r.rotation.z = t * 0.15 * (i % 2 ? -1 : 1);
      r.material.opacity = 0.55 + 0.35 * Math.sin(t * 1.6 - i * 0.8);
    });
    dust.rotation.y = t * 0.01;
    dust.position.y = Math.sin(t * 0.2) * 0.1;
    fdata.forEach((f, i) => {
      dummy.position.set(
        Math.cos(f.a + t * 0.05 * f.k) * f.r,
        f.y + Math.sin(t * 0.4 * f.k + f.z) * 0.3,
        Math.sin(f.a + t * 0.05 * f.k) * f.r * 0.6 - 1.5,
      );
      dummy.rotation.set(t * f.k + f.z, t * f.k * 0.7, 0);
      dummy.scale.setScalar(f.s);
      dummy.updateMatrix();
      fcubes.setMatrixAt(i, dummy.matrix);
    });
    fcubes.instanceMatrix.needsUpdate = true;

    composer.render();
    adapt(dt);
  }

  function start() {
    if (running) return;
    running = true;
    last = performance.now();
    lastRender = 0;
    rafId = requestAnimationFrame(loop);
  }
  function stop() {
    running = false;
    if (rafId) cancelAnimationFrame(rafId);
    rafId = 0;
  }

  const onVisibility = () => {
    if (document.hidden) stop();
    else start();
  };
  document.addEventListener("visibilitychange", onVisibility);
  let intersectionObserver = null;
  if ("IntersectionObserver" in window) {
    intersectionObserver = new IntersectionObserver(
      (entries) => {
        const visible = entries.some((entry) => entry.isIntersecting);
        if (visible) start();
        else stop();
      },
      { threshold: 0.05 },
    );
    intersectionObserver.observe(container);
  }

  const onContextLost = (event) => {
    event.preventDefault();
    stop();
    options.onLost?.();
  };
  canvas.addEventListener("webglcontextlost", onContextLost);

  function dispose() {
    stop();
    if (returnTimer) clearTimeout(returnTimer);
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("resize", resize);
    mq.removeEventListener?.("change", onMotionChange);
    resizeObserver?.disconnect();
    intersectionObserver?.disconnect();
    canvas.removeEventListener("pointermove", onPointerMove);
    canvas.removeEventListener("pointerdown", onPointerDown);
    canvas.removeEventListener("pointerleave", onPointerLeave);
    canvas.removeEventListener("webglcontextlost", onContextLost);
    renderer.dispose();
  }

  /* Boot: build, then run. On failure the caller keeps its 2D fallback. */
  build()
    .then(() => start())
    .catch((err) => {
      buildError = err?.message || String(err);
      options.onLost?.(buildError);
    });

  return {
    mode: "webgl",
    setState,
    setMouth,
    blink: forceBlink,
    gaze: setGaze,
    pulse: () => pulseAt(0, 0.2),
    stats: () => ({
      ready,
      error: buildError,
      cubes: mesh ? mesh.count : 0,
      total: N0,
      fps: Math.round(fps),
      state: stateName,
      dpr: renderer.getPixelRatio(),
      reduced,
    }),
    dispose,
  };
}

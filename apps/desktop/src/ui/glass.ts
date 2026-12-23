// The painting behind the main screen and the glass over it, drawn by WebGL in three passes: the
// hills into a texture, the snow over them into a second one, then every [data-glass] element as a
// thick pane that bends the painting at its edge and frosts it in the middle. The hills are the
// costly pass and barely move, so they repaint seldom while the snow falls smoothly. Without WebGL
// the panes are plain translucent boxes.
import { motion } from "./motion.js";
import { paintingOf } from "./paintings.js";

const MAX_PANES = 6;
/** Least ms between frames: snow at 55 to 80 a second on any screen, mist alone (or a slow PC) at 30. */
const SMOOTH = 11.5;
const CALM = 31;
const NOISE = `
float h(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
  return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
float fb(vec2 p){float a=.5,s=0.;for(int i=0;i<4;i++){s+=a*n(p);p=p*2.03+7.1;a*=.5;}return s;}`;

const VERTEX = `#version 300 es
in vec2 p;out vec2 u;void main(){u=p*.5+.5;gl_Position=vec4(p,0.,1.);}`;

const PAINTING = `#version 300 es
precision highp float;in vec2 u;out vec4 o;
uniform vec2 r;uniform float t,range,hz,amp;uniform vec3 c[4];uniform sampler2D yr;${NOISE}
void main(){
  float as=r.x/r.y;vec2 p=vec2((u.x-.5)*as,u.y);
  float m=fb(vec2(p.x*1.3+t*.012,p.y*2.6-t*.006));
  vec3 a=mix(c[1],c[0],smoothstep(hz-.1,1.02,u.y+(m-.5)*.25));
  if(range>.5){ // three ridges, as high as the habits were kept that week
    vec3 v=texture(yr,vec2(u.x*.98+.01,.5)).rgb;
    for(int i=0;i<3;i++){float f=float(i)/2.,k=i==0?v.r:i==1?v.g:v.b;
      float y=(.2+k*.95)*mix(hz*1.5,hz*.62,f)+(n(vec2(p.x*(16.+f*9.),f*9.))-.5)*.035+(n(vec2(p.x*60.,f*5.))-.5)*.008;
      vec3 q=mix(c[2],c[3],f*f*.4+f*.6);
      a=mix(a,mix(mix(q,c[1],.55*(1.-f)),q,smoothstep(0.,.3,y-u.y+.12*f)),smoothstep(y+.003,y-.003,u.y));}
  }else{ // five hills, each nearer and darker, with haze at their feet
    for(int i=0;i<5;i++){float f=float(i)/4.,x=p.x*(1.5+f*.9)+t*.004*(.16+f*.75)+float(i)*13.7;
      float hh=(fb(vec2(x,float(i)*3.1))-.42)*amp*(1.25-f*.45)+(n(vec2(x*9.,float(i)))-.5)*amp*.05;
      float y=hz-f*hz*.86+hh,e=smoothstep(y+.004,y-.004,u.y+(n(p*140.)-.5)*.004);
      a=mix(a,mix(c[2],c[3],f),e*mix(1.,mix(.2,.75,f),smoothstep(0.,.2,y-u.y)));}
    a=mix(a,c[1],smoothstep(.5,.8,fb(vec2(p.x*.9-t*.02,p.y*4.+2.)))*.35*smoothstep(0.,.25,hz+.1-abs(u.y-hz*.6)*1.6));
  }
  o=vec4(a,1.);}`;

const SNOW = `#version 300 es
precision highp float;in vec2 u;out vec4 o;
uniform vec2 r;uniform float t,snow;uniform vec3 white;uniform sampler2D s;${NOISE}
void main(){
  vec2 p=vec2((u.x-.5)*r.x/r.y,u.y);vec3 a=texture(s,u).rgb;
  if(snow>0.)for(int i=0;i<3;i++){float k=9.+float(i)*7.;
    vec2 g=vec2(p.x*k+sin(t*.3+float(i))*.6,u.y*k+t*(.35+.12*float(i))),id=floor(g);float q=h(id+float(i)*17.);
    vec2 z=fract(g)-.5-(vec2(q,h(id+3.))-.5)*.7;
    a=mix(a,white,smoothstep(.075,.02,length(z))*step(.72,q)*snow*.85);}
  o=vec4(a,1.);}`;

const GLASS = `#version 300 es
precision highp float;in vec2 u;out vec4 o;
uniform vec2 r;uniform vec4 bx[${MAX_PANES}],tint;uniform vec2 rd[${MAX_PANES}];uniform sampler2D s;${NOISE}
float sd(vec2 p,vec4 b,float k){vec2 e=abs(p-b.xy)-b.zw+k;return length(max(e,0.))+min(max(e.x,e.y),0.)-k;}
vec3 S(vec2 p,float l){return textureLod(s,vec2(p.x/r.x,1.-p.y/r.y),l).rgb;}
vec3 F(vec2 p,float l,float w){return (S(p,l)*2.+S(p+vec2(w,0),l)+S(p-vec2(w,0),l)+S(p+vec2(0,w),l)+S(p-vec2(0,w),l)
  +S(p+w*.7,l)+S(p-w*.7,l)+S(p+vec2(w,-w)*.7,l)+S(p+vec2(-w,w)*.7,l))/10.;}
void main(){
  vec2 p=vec2(u.x,1.-u.y)*r;vec3 a=S(p,0.);
  for(int i=0;i<${MAX_PANES};i++){float al=rd[i].y;if(al<.01)continue;vec4 b=bx[i];float k=min(rd[i].x,min(b.z,b.w));
    a*=1.-.17*al*exp(-max(sd(p-vec2(0,14),b,k),0.)/24.)*step(0.,sd(p,b,k));}
  for(int i=0;i<${MAX_PANES};i++){float al=rd[i].y;if(al<.01)continue;vec4 b=bx[i];
    float k=min(rd[i].x,min(b.z,b.w)),q=sd(p,b,k);if(q>1.)continue;
    vec2 N=normalize(vec2(sd(p+vec2(1,0),b,k)-sd(p-vec2(1,0),b,k),sd(p+vec2(0,1),b,k)-sd(p-vec2(0,1),b,k))+1e-5);
    float W=min(22.,min(b.z,b.w)*.7),e=clamp(1.+q/W,0.,1.),e3=e*e*e;vec2 f=-N*e3*46.;float l=mix(4.2,.6,e*e),w=mix(20.,1.,e);
    vec3 g=vec3(F(p+f*.86,l,w).r,F(p+f,l,w).g,F(p+f*1.16,l,w).b);
    g=mix(vec3(dot(g,vec3(.3,.6,.1))),g,1.18);g=mix(g,tint.rgb,tint.a*mix(1.,.5,e3));
    float L=dot(N,normalize(vec2(-.55,-.83))),rim=smoothstep(-2.2,-.6,q);
    g+=(.10+.62*pow(max(L,0.),1.6)+.34*pow(max(-L,0.),2.5))*rim+.09*e3*max(L,0.);g-=.05*e3*max(-L,0.)*(1.-rim);
    a=mix(a,g,al*smoothstep(.6,-.6,q));}
  o=vec4(a+(h(gl_FragCoord.xy)-.5)*.014,1.);}`;

/** What the painting follows: where the hills start (0-1 of the height), how rough they are, and the year's ridges. */
interface Sky {
  horizon: number;
  calm: boolean;
  /** 52 weeks x RGBA, one ridge per colour. */
  year: Uint8Array | null;
}
let sky: Sky = { horizon: 0.7, calm: false, year: null };
let kick: () => void = () => undefined;

/** Point the painting at a new state; it eases there. */
export function setSky(next: Partial<Sky>): void {
  sky = { ...sky, ...next };
  kick();
}
/** Something on the page moves: draw at full rate for the next second. */
export const wake = (): void => kick();

const rgb = (c: string): number[] => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16) / 255);

export function startGlass(): void {
  document.getElementById("sky")?.remove();
  const cv = document.createElement("canvas");
  cv.id = "sky";
  cv.setAttribute("aria-hidden", "true");
  document.body.prepend(cv);
  const gl = cv.getContext("webgl2", { antialias: false, alpha: false });
  document.documentElement.classList.toggle("nogl", !gl);
  if (!gl) return;

  const program = (fragment: string, names: string[]): [WebGLProgram, Record<string, WebGLUniformLocation | null>] => {
    const pr = gl.createProgram();
    for (const [kind, src] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const sh = gl.createShader(kind);
      if (!sh) continue; // only when the context is already lost
      gl.shaderSource(sh, src);
      gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS) && !gl.isContextLost()) console.error(gl.getShaderInfoLog(sh));
      gl.attachShader(pr, sh);
    }
    gl.bindAttribLocation(pr, 0, "p");
    gl.linkProgram(pr);
    return [pr, Object.fromEntries(names.map((k) => [k, gl.getUniformLocation(pr, k)]))];
  };
  const [paintP, A] = program(PAINTING, ["r", "t", "range", "hz", "amp", "c", "yr"]);
  const [snowP, C] = program(SNOW, ["r", "t", "snow", "white", "s"]);
  const [glassP, B] = program(GLASS, ["r", "bx", "tint", "rd", "s"]);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  const texture = (min: number): WebGLTexture => {
    const x = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, x);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, min], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]] as const) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return x;
  };
  const yearTex = texture(gl.LINEAR);
  const hills = texture(gl.LINEAR);
  const pic = texture(gl.LINEAR_MIPMAP_LINEAR);
  const hillsTarget = gl.createFramebuffer();
  const target = gl.createFramebuffer();

  let W = 0;
  let H = 0;
  let time = 20;
  let last = 0;
  let tick = 0;
  /** When the hills were last painted. */
  let painted = -Infinity;
  /** Average time between frames, and the shortest one allowed while it snows. */
  let pace = 0;
  let gap = SMOOTH;
  let busy = 0;
  let running = false;
  let dead = false;
  let now: number[] | null = null;
  let year: Uint8Array | null = null;

  /** Colours, horizon, roughness and snow as one list, so everything eases together. */
  const goal = (): { v: number[]; tint: number[]; range: boolean } => {
    const root = document.documentElement.dataset;
    const p = paintingOf(root.painting);
    const dark = root.mode !== "light";
    const [tint, strength] = p.glass[dark ? 1 : 0];
    return {
      v: [...(dark ? p.dark : p.light).flatMap(rgb), p.range ? Math.min(sky.horizon, 0.52) : sky.horizon, p.amp * (sky.calm ? 0.6 : 1), p.snow ? 1 : 0],
      tint: [...rgb(tint), strength],
      range: !!p.range,
    };
  };
  const size = (): void => {
    const k = Math.min(devicePixelRatio || 1, 1.5);
    const w = Math.max(2, Math.floor(innerWidth * k));
    const h = Math.max(2, Math.floor(innerHeight * k));
    if (w === W && h === H) return;
    W = cv.width = w;
    H = cv.height = h;
    for (const [tex, fb] of [[hills, hillsTarget], [pic, target]] as const) {
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    }
    painted = -Infinity;
  };
  const paint = (v: number[], range: boolean): void => {
    if (year !== sky.year && sky.year) {
      year = sky.year;
      gl.bindTexture(gl.TEXTURE_2D, yearTex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 52, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, year);
    }
    gl.useProgram(paintP);
    gl.bindFramebuffer(gl.FRAMEBUFFER, hillsTarget);
    gl.viewport(0, 0, W, H);
    gl.uniform2f(A.r ?? null, W, H);
    gl.uniform1f(A.t ?? null, time);
    gl.uniform1f(A.range ?? null, range && year ? 1 : 0);
    gl.uniform1f(A.hz ?? null, v[15] ?? 0);
    gl.uniform1f(A.amp ?? null, v[16] ?? 0);
    gl.uniform3fv(A.c ?? null, v.slice(0, 12));
    gl.bindTexture(gl.TEXTURE_2D, yearTex);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
  /** The hills with the snow over them, as the glass will see them. */
  const letItSnow = (v: number[]): void => {
    gl.useProgram(snowP);
    gl.bindFramebuffer(gl.FRAMEBUFFER, target);
    gl.viewport(0, 0, W, H);
    gl.uniform2f(C.r ?? null, W, H);
    gl.uniform1f(C.t ?? null, time);
    gl.uniform1f(C.snow ?? null, v[17] ?? 0);
    gl.uniform3fv(C.white ?? null, v.slice(12, 15));
    gl.bindTexture(gl.TEXTURE_2D, hills);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindTexture(gl.TEXTURE_2D, pic);
    gl.generateMipmap(gl.TEXTURE_2D);
  };
  const panes = (tint: number[]): void => {
    const box = new Float32Array(MAX_PANES * 4);
    const rd = new Float32Array(MAX_PANES * 2);
    [...document.querySelectorAll("[data-glass]")].slice(0, MAX_PANES).forEach((el, i) => {
      const q = el.getBoundingClientRect();
      const cs = getComputedStyle(el);
      box.set([q.x + q.width / 2, q.y + q.height / 2, q.width / 2, q.height / 2], i * 4);
      rd.set([parseFloat(cs.borderTopLeftRadius) || 0, q.width ? Number(cs.opacity) : 0], i * 2);
    });
    gl.useProgram(glassP);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, W, H);
    gl.uniform2f(B.r ?? null, innerWidth, innerHeight);
    gl.uniform4fv(B.bx ?? null, box);
    gl.uniform4fv(B.tint ?? null, tint);
    gl.uniform2fv(B.rd ?? null, rd);
    gl.bindTexture(gl.TEXTURE_2D, pic);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  /** The snow and mist drift only while Narai is the window in use; a timer app is open all day. */
  const drifting = (): boolean => motion() === "full" && document.hasFocus() && !document.hidden;
  const loop = (ts: number): void => {
    if (dead) return;
    const live = ts < busy;
    if (!live && !drifting()) {
      running = false;
      return;
    }
    requestAnimationFrame(loop);
    const snowing = (now?.[17] ?? 0) > 0.01;
    if (!live && ts - last < (snowing ? gap : CALM)) return;
    if (!live && snowing && gap === SMOOTH && ts - last < 200) {
      pace += (ts - last - pace) * 0.03;
      if (pace > 24) gap = CALM; // this PC cannot keep up: an even 30 looks better than a ragged 40
    }
    const dt = Math.min(0.05, (ts - last) / 1000 || 0);
    last = ts;
    const g = goal();
    if (!now || motion() !== "full") now = g.v;
    else {
      if (drifting()) time += dt;
      now = now.map((v, i) => v + ((g.v[i] ?? 0) - v) * Math.min(1, dt * 3));
    }
    size();
    const due = painted < 0 || (live ? tick++ % 2 === 0 : ts - painted > 60);
    if (due) {
      paint(now, g.range);
      painted = ts;
    }
    if (due || snowing) letItSnow(now);
    panes(g.tint);
  };
  kick = () => {
    busy = performance.now() + 1400;
    if (running || dead) return;
    running = true;
    requestAnimationFrame(loop);
  };
  // A sleeping laptop or a driver update drops the GPU context: build everything again.
  cv.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    dead = true;
  });
  cv.addEventListener("webglcontextrestored", startGlass);
  kick();
}

for (const k of ["wheel", "keydown", "pointerdown", "resize", "focus"]) addEventListener(k, () => kick(), { passive: true });
document.addEventListener("scroll", () => kick(), true);
document.addEventListener("look", () => kick());
document.addEventListener("visibilitychange", () => kick());

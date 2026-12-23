// The backgrounds of the small windows, drawn by one WebGL context and copied into each canvas.
// Settings uses the same pictures for its previews.
import type { Look } from "./backgrounds.js";

export interface SkyShape {
  /** Where the hills start, 0-1 of the height. */
  horizon: number;
  /** How much of the tint lies over the picture, so text on it reads. */
  veil: number;
  snow: number;
  /** Height of the snow piled up at the bottom, in px. */
  bank: number;
}

const FRAGMENT = `#version 300 es
precision highp float;in vec2 u;out vec4 o;uniform vec2 r;uniform float t,k,hz,amp,snow,veil,bank;uniform vec3 c[5],tint;
float h(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
float fb(vec2 p){float a=.5,s=0.;for(int i=0;i<4;i++){s+=a*n(p);p=p*2.03+7.1;a*=.5;}return s;}
void main(){
  float as=r.x/r.y,al=1.;vec2 p=vec2((u.x-.5)*as,u.y),x=u*r;vec3 a=mix(c[1],c[0],u.y);
  if(k<.5){
    float m=fb(vec2(p.x*1.3+t*.012,p.y*2.6-t*.006));a=mix(c[1],c[0],smoothstep(hz-.1,1.02,u.y+(m-.5)*.25));
    for(int i=0;i<5;i++){float f=float(i)/4.,q=p.x*(1.5+f*.9)+t*.004*(.16+f*.75)+float(i)*13.7;
      float hh=(fb(vec2(q,float(i)*3.1))-.42)*amp*(1.25-f*.45)+(n(vec2(q*9.,float(i)))-.5)*amp*.05,y=hz-f*hz*.86+hh,e=smoothstep(y+.006,y-.006,u.y);
      a=mix(a,mix(c[2],c[3],f),e*mix(1.,mix(.2,.75,f),smoothstep(0.,.2,y-u.y)));}
    a=mix(a,c[1],smoothstep(.5,.8,fb(vec2(p.x*.9-t*.02,p.y*4.+2.)))*.35*smoothstep(0.,.25,hz+.1-abs(u.y-hz*.6)*1.6));
  }else if(k<2.5){
    a=mix(c[1],c[0],smoothstep(.0,.8,u.y));a=mix(a,c[1]*1.25,.5*smoothstep(.45,.8,fb(vec2(p.x+p.y*1.3,p.y-p.x*.5)*2.)));
    for(int i=0;i<3;i++){float s=11.+float(i)*13.;vec2 g=x/s,id=floor(g);float q=h(id+float(i)*31.);vec2 f=fract(g)-.5-(vec2(q,h(id+4.))-.5)*.7;
      a+=c[4]*step(.8,q)*smoothstep(.9+.35*float(i),0.,length(f)*s)*(.4+.35*sin(t*(.5+q)+q*60.));}
    float y=.13+(fb(vec2(p.x*1.6,2.))-.45)*.2;a=mix(a,c[3],smoothstep(y+.008,y-.008,u.y));
  }else if(k<3.5){
    a=mix(c[1],c[0],u.y);for(int i=0;i<3;i++){float f=float(i),w=fb(vec2(p.x*.9+f*4.+t*.03,t*.02+f)),y=.25+f*.13+(w-.5)*.7,d=u.y-y;
      float ray=.55+.45*n(vec2(p.x*16.+w*9.+f*8.,t*.18));a+=mix(c[2],c[3],clamp(d*2.+f*.25,0.,1.))*ray*smoothstep(-.03,.03,d)*exp(-max(d,0.)*3.6)*.42;}
    float y=.1+(fb(vec2(p.x*1.6,2.))-.45)*.18;a=mix(a,c[4],smoothstep(y+.008,y-.008,u.y));
  }else if(k<5.5){
    vec2 q=p*1.25;float w=fb(q+vec2(t*.016,-t*.02)),v=fb(q*1.6+vec2(w*2.6,-w*1.8)+t*.012);
    a=mix(c[0],c[2],smoothstep(.4,.78,v)*.72);a=mix(a,c[3],smoothstep(.56,.86,v*.6+w*.5)*.55);
  }else if(k<6.5){
    a=mix(c[0],c[1],fb(x/90.)*.7);float s=0.;for(int i=0;i<3;i++){float g=float(i)*1.9+.4;mat2 m=mat2(cos(g),-sin(g),sin(g),cos(g));vec2 q=m*x;s+=smoothstep(.79,.95,n(q*vec2(.035,.5)+float(i)*9.))*smoothstep(.45,.75,n(q*.03+4.));}a=mix(a,c[2],s*.38);
  }else if(k<7.5){al=0.;a=vec3(0);
  }else if(k<8.5){ // ice creeping in from the rim of clear glass
    float d=min(min(x.x,r.x-x.x),min(x.y,r.y-x.y)),w=fb(x/26.),R=min(min(r.x,r.y)*.16,17.)+3.;float e=smoothstep(R*(.6+w),0.,d);
    float v=0.;for(int i=0;i<3;i++){float g=float(i)*1.047;vec2 q=vec2(cos(g)*x.x+sin(g)*x.y,cos(g)*x.y-sin(g)*x.x);v=max(v,1.-abs(n(q*vec2(.05,.34)+w*2.)*2.-1.));}
    al=e*e*(.2+.7*smoothstep(.72,1.,v));a=vec3(.93,.97,1.);
  }else if(k<9.5){a=tint;
  }else{
    float m=fb(vec2(p.x*1.3+t*.012,p.y*2.6));a=mix(c[1],c[0],smoothstep(hz-.1,1.02,u.y+(m-.5)*.25));
    for(int i=0;i<3;i++){float f=float(i)/2.;float y=mix(hz*1.25,hz*.45,f)+(fb(vec2(p.x*(2.2+f)+float(i)*9.+t*.003,f*9.))-.5)*amp*1.5+(n(vec2(p.x*(16.+f*9.),f*9.))-.5)*.03;
      vec3 q=mix(c[2],c[3],f*f*.4+f*.6);a=mix(a,mix(mix(q,c[1],.55*(1.-f)),q,smoothstep(0.,.3,y-u.y+.12*f)),smoothstep(y+.005,y-.005,u.y));}
  }
  if(al>.9)a=mix(a,tint,veil);
  float s=0.;if(snow>0.)for(int i=0;i<3;i++){float z=44.-float(i)*11.;vec2 g=vec2(x.x/z+sin(t*.3+float(i))*.5,x.y/z+t*(.3+.1*float(i))),id=floor(g);float q=h(id+float(i)*17.);
    vec2 f=fract(g)-.5-(vec2(q,h(id+3.))-.5)*.7;s=max(s,smoothstep(3.1-.6*float(i),.8,length(f)*z)*step(.62,q)*snow*.85);}
  vec3 S=k<7.4||k>7.6?c[4]:vec3(1.);
  if(bank>0.){float y=bank+(fb(vec2(x.x*.012,1.))-.5)*bank*.55;float e=smoothstep(y+.8,y-.8,x.y);S=mix(S,mix(c[4],c[2],.35*smoothstep(y,0.,x.y)),e);s=max(s,e*.96);}
  a=mix(a,S,s);al=max(al,s);
  o=vec4(a*al,al);}`;
const VERTEX = "#version 300 es\nin vec2 p;out vec2 u;void main(){u=p*.5+.5;gl_Position=vec4(p,0.,1.);}";
const MAX_W = 1400;
const MAX_H = 900;

interface Painter {
  cv: HTMLCanvasElement;
  gl: WebGL2RenderingContext;
  at: Record<string, WebGLUniformLocation | null>;
}
let painter: Painter | null = null;
let failed = false;

const rgb = (c: string): number[] => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16) / 255);

function start(): Painter | null {
  const cv = document.createElement("canvas");
  cv.width = MAX_W;
  cv.height = MAX_H;
  const gl = cv.getContext("webgl2", { alpha: true, antialias: false, premultipliedAlpha: true, preserveDrawingBuffer: true });
  if (!gl) return null;
  const pr = gl.createProgram();
  for (const [kind, src] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const sh = gl.createShader(kind);
    if (!sh) return null;
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS) && !gl.isContextLost()) console.error(gl.getShaderInfoLog(sh));
    gl.attachShader(pr, sh);
  }
  gl.bindAttribLocation(pr, 0, "p");
  gl.linkProgram(pr);
  gl.useProgram(pr);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  gl.enable(gl.SCISSOR_TEST);
  gl.clearColor(0, 0, 0, 0);
  // A sleeping laptop or a driver update drops the context: the next draw builds a new one.
  cv.addEventListener("webglcontextlost", () => {
    painter = null;
    document.dispatchEvent(new Event("sky-lost"));
  });
  return { cv, gl, at: Object.fromEntries(["r", "t", "k", "hz", "amp", "snow", "veil", "bank", "c", "tint"].map((k) => [k, gl.getUniformLocation(pr, k)])) };
}

/** Draw `look` into `el` at `w` x `h` CSS px. Without WebGL the canvas stays empty and the CSS tint shows. */
export function drawSky(el: HTMLCanvasElement, look: Look, shape: SkyShape, time: number, w = el.clientWidth, h = el.clientHeight): void {
  if (!w || !h || failed) return;
  painter ??= start();
  const c = el.getContext("2d");
  if (!painter || !c) {
    failed = true;
    return;
  }
  const { cv, gl, at } = painter;
  const s = Math.min(devicePixelRatio || 1, 2, MAX_W / w, MAX_H / h);
  const pw = Math.max(1, Math.floor(w * s));
  const ph = Math.max(1, Math.floor(h * s));
  if (el.width !== pw || el.height !== ph) {
    el.width = pw;
    el.height = ph;
  }
  gl.viewport(0, 0, pw, ph);
  gl.scissor(0, 0, pw, ph);
  gl.clear(gl.COLOR_BUFFER_BIT);
  gl.uniform2f(at.r ?? null, w, h);
  for (const [k, v] of [["t", time], ["k", look.kind], ["hz", shape.horizon], ["amp", look.amp], ["snow", look.snow * shape.snow], ["veil", shape.veil], ["bank", shape.bank]] as const) gl.uniform1f(at[k] ?? null, v);
  gl.uniform3fv(at.c ?? null, look.colours.flatMap(rgb));
  gl.uniform3fv(at.tint ?? null, rgb(look.tint));
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  c.clearRect(0, 0, pw, ph);
  c.drawImage(cv, 0, MAX_H - ph, pw, ph, 0, 0, pw, ph);
}

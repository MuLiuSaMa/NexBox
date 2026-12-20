"use client";

import { useEffect, useRef, useState } from "react";

const FILTER_ID = "nexbox-liquid-glass-filter";

// 灵动岛专用折射滤镜：全局滤镜 scale=1 几乎不可见，灵动岛需要肉眼可见的边缘折射；
// 且胶囊只有 30px 高，位移贴图需要更宽的垂直边缘带才能在矮胶囊上呈现折射
export const ISLAND_FILTER_ID = "nexbox-island-glass-filter";
const ISLAND_MAP_W = 400, ISLAND_MAP_H = 100, ISLAND_MAP_E = 20;
const ISLAND_SCALE = 30;

export function supportsSvgBackdropFilter(): boolean {
  try {
    const ua = navigator.userAgent || "";
    if ((/Safari/.test(ua) && !/Chrome/.test(ua)) || /Firefox/.test(ua)) return false;
    const div = document.createElement("div");
    div.style.backdropFilter = `url(#${FILTER_ID})`;
    return div.style.backdropFilter !== "";
  } catch {
    return false;
  }
}

function generateDisplacementMap(W = 400, H = 200, E = 10): string {
  const svg =
    `<svg viewBox="0 0 ${W} ${H}" xmlns="http://www.w3.org/2000/svg">` +
    `<defs>` +
    `<linearGradient id="et" x1="0" y1="0" x2="0" y2="1">` +
    `<stop offset="0%" stop-color="rgb(128,128,0)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="eb" x1="0" y1="1" x2="0" y2="0">` +
    `<stop offset="0%" stop-color="rgb(128,128,255)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="el" x1="0" y1="0" x2="1" y2="0">` +
    `<stop offset="0%" stop-color="rgb(0,128,128)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="er" x1="1" y1="0" x2="0" y2="0">` +
    `<stop offset="0%" stop-color="rgb(255,128,128)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="ec-tl" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0%" stop-color="rgb(0,128,0)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="ec-tr" x1="1" y1="0" x2="0" y2="1">` +
    `<stop offset="0%" stop-color="rgb(255,128,0)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="ec-bl" x1="0" y1="1" x2="1" y2="0">` +
    `<stop offset="0%" stop-color="rgb(0,128,255)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `<linearGradient id="ec-br" x1="1" y1="1" x2="0" y2="0">` +
    `<stop offset="0%" stop-color="rgb(255,128,255)"/><stop offset="100%" stop-color="rgb(128,128,128)"/>` +
    `</linearGradient>` +
    `</defs>` +
    `<rect width="${W}" height="${H}" fill="rgb(128,128,128)"/>` +
    `<rect x="0" y="0"     width="${W}" height="${E}" fill="url(#et)"/>` +
    `<rect x="0" y="${H - E}" width="${W}" height="${E}" fill="url(#eb)"/>` +
    `<rect x="0" y="0"     width="${E}" height="${H}" fill="url(#el)"/>` +
    `<rect x="${W - E}" y="0" width="${E}" height="${H}" fill="url(#er)"/>` +
    `<rect x="0"             y="0"             width="${E}" height="${E}" fill="url(#ec-tl)"/>` +
    `<rect x="${W - E}"      y="0"             width="${E}" height="${E}" fill="url(#ec-tr)"/>` +
    `<rect x="0"             y="${H - E}"      width="${E}" height="${E}" fill="url(#ec-bl)"/>` +
    `<rect x="${W - E}"      y="${H - E}"      width="${E}" height="${E}" fill="url(#ec-br)"/>` +
    `</svg>`;
  return "data:image/svg+xml," + encodeURIComponent(svg);
}

export function LiquidGlassSvgFilter() {
  const mapRef = useRef<string>("");

  useEffect(() => {
    mapRef.current = generateDisplacementMap();
    const islandMap = generateDisplacementMap(ISLAND_MAP_W, ISLAND_MAP_H, ISLAND_MAP_E);
    const maps: Array<[string, string]> = [
      ["nexbox-glass-displacement-map", mapRef.current],
      ["nexbox-island-displacement-map", islandMap],
    ];
    for (const [id, href] of maps) {
      const img = document.getElementById(id);
      if (img) {
        img.setAttribute("href", href);
        try { img.setAttributeNS("http://www.w3.org/1999/xlink", "href", href); } catch { /* */ }
      }
    }
  }, []);

  return (
    <svg className="real-liquid-glass-svg-defs" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" focusable="false">
      <defs>
        <filter id={FILTER_ID} colorInterpolationFilters="sRGB" x="-50%" y="-50%" width="200%" height="200%">
          <feImage
            id="nexbox-glass-displacement-map"
            x="0" y="0" width="100%" height="100%"
            preserveAspectRatio="none"
            result="map"
          />
          <feDisplacementMap
            in="SourceGraphic"
            in2="map"
            scale="1"
            xChannelSelector="R"
            yChannelSelector="B"
          />
        </filter>
        <filter id={ISLAND_FILTER_ID} colorInterpolationFilters="sRGB" x="-50%" y="-50%" width="200%" height="200%">
          <feImage
            id="nexbox-island-displacement-map"
            x="0" y="0" width="100%" height="100%"
            preserveAspectRatio="none"
            result="map"
          />
          <feDisplacementMap
            in="SourceGraphic"
            in2="map"
            scale={ISLAND_SCALE}
            xChannelSelector="R"
            yChannelSelector="B"
          />
        </filter>
      </defs>
    </svg>
  );
}

export function useLiquidGlassRefraction(_enabled?: boolean) {
  const [svgSupported] = useState(() => supportsSvgBackdropFilter());
  return { svgSupported };
}

export interface NavigationLensFrame {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
  lift: number;
  vertical: boolean;
  dark: boolean;
  blur: number;
  brightness: number;
  contrast: number;
  saturation: number;
  opacity: number;
  source: HTMLImageElement | HTMLVideoElement | HTMLCanvasElement | null;
  bar: { x: number; y: number; width: number; height: number; radius: number };
  content?: { canvas: HTMLCanvasElement; x: number; y: number; width: number; height: number };
  contentOnly?: boolean;
  contentColor: string;
  selectedContentColor: string;
  activeItem: { x: number; y: number; width: number; height: number };
  switchTrack?: { x: number; y: number; width: number; height: number; restSize: number; color: [number, number, number] };
  restFill?: [number, number, number, number];
}

export async function captureNavigationContent(container: HTMLElement, baseColor?: string) {
  await document.fonts.ready;
  const bounds = container.getBoundingClientRect();
  const canvas = document.createElement("canvas");
  const scale = 2;
  canvas.width = Math.max(1, Math.ceil(bounds.width * scale));
  canvas.height = Math.max(1, Math.ceil(bounds.height * scale));
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.scale(scale, scale);
  const tasks: Promise<void>[] = [];
  for (const anchor of container.querySelectorAll<HTMLAnchorElement>("a")) {
    const anchorBounds = anchor.getBoundingClientRect();
    const x = anchor.offsetLeft;
    const y = anchor.offsetTop;
    for (const svg of anchor.querySelectorAll("svg")) {
      const rect = svg.getBoundingClientRect();
      const color = baseColor ?? getComputedStyle(svg).color;
      const copy = svg.cloneNode(true) as SVGElement;
      copy.setAttribute("xmlns", "http://www.w3.org/2000/svg");
      copy.setAttribute("width", String(rect.width));
      copy.setAttribute("height", String(rect.height));
      copy.style.color = color;
      copy.setAttribute("stroke", color);
      const source = "data:image/svg+xml," + encodeURIComponent(new XMLSerializer().serializeToString(copy));
      tasks.push(new Promise((resolve) => {
        const image = new Image();
        image.onload = () => {
          context.drawImage(image, x + rect.x - anchorBounds.x, y + rect.y - anchorBounds.y, rect.width, rect.height);
          resolve();
        };
        image.onerror = () => resolve();
        image.src = source;
      }));
    }
    for (const image of anchor.querySelectorAll("img")) {
      if (!image.complete || image.naturalWidth === 0) continue;
      const rect = image.getBoundingClientRect();
      context.drawImage(image, x + rect.x - anchorBounds.x, y + rect.y - anchorBounds.y, rect.width, rect.height);
    }
    for (const label of anchor.querySelectorAll("p")) {
      const rect = label.getBoundingClientRect();
      const style = getComputedStyle(label);
      context.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      context.textAlign = "center";
      context.textBaseline = "middle";
      context.fillStyle = baseColor ?? style.color;
      context.fillText(label.textContent || "", x + rect.x - anchorBounds.x + rect.width / 2,
        y + rect.y - anchorBounds.y + rect.height / 2, rect.width);
    }
  }
  await Promise.all(tasks);
  return canvas;
}

export function navigationLensOutline(x: number, y: number, width: number, height: number, cornerRadius = 24) {
  const radius = Math.min(cornerRadius, width / 2, height / 2);
  let path = `M ${x + radius} ${y} H ${x + width - radius}`;
  const centers = [
    [x + width - radius, y + radius], [x + width - radius, y + height - radius],
    [x + radius, y + height - radius], [x + radius, y + radius],
  ];
  for (let corner = 0; corner < 4; corner++) {
    const [cx, cy] = centers[corner];
    for (let step = 0; step <= 24; step++) {
      const angle = -Math.PI / 2 + corner * Math.PI / 2 + step * Math.PI / 48;
      const cos = Math.cos(angle);
      const sin = Math.sin(angle);
      path += ` L ${(cx + radius * Math.sign(cos) * Math.sqrt(Math.abs(cos))).toFixed(2)}` +
        ` ${(cy + radius * Math.sign(sin) * Math.sqrt(Math.abs(sin))).toFixed(2)}`;
    }
  }
  return path + " Z";
}

export function navigationBarOutline(width: number, height: number, center: number, reach: number, lift: number, vertical: boolean) {
  const across = vertical ? width : height;
  const along = vertical ? height : width;
  const radius = Math.min(24, across / 2, along / 2);
  const middle = Math.max(radius, Math.min(along - radius, center));
  const start = Math.max(radius, middle - reach);
  const end = Math.min(along - radius, middle + reach);
  const depth = 4.3 * Math.max(0, Math.min(1, lift));
  const point = (x: number, y: number) => vertical ? `${x.toFixed(2)} ${y.toFixed(2)}` : `${y.toFixed(2)} ${x.toFixed(2)}`;
  const before = start + (middle - start) * 0.5;
  const after = middle + (end - middle) * 0.5;
  return `M ${point(radius, 0)} L ${point(across - radius, 0)} Q ${point(across, 0)} ${point(across, radius)}` +
    ` L ${point(across, start)} C ${point(across, before)} ${point(across - depth, before)} ${point(across - depth, middle)}` +
    ` C ${point(across - depth, after)} ${point(across, after)} ${point(across, end)}` +
    ` L ${point(across, along - radius)} Q ${point(across, along)} ${point(across - radius, along)}` +
    ` L ${point(radius, along)} Q ${point(0, along)} ${point(0, along - radius)}` +
    ` L ${point(0, end)} C ${point(0, after)} ${point(depth, after)} ${point(depth, middle)}` +
    ` C ${point(depth, before)} ${point(0, before)} ${point(0, start)}` +
    ` L ${point(0, radius)} Q ${point(0, 0)} ${point(radius, 0)} Z`;
}

const NAVIGATION_LENS_VERTEX = `
attribute vec2 aPosition;
varying vec2 vUv;
void main() {
  vUv = vec2(aPosition.x * 0.5 + 0.5, 0.5 - aPosition.y * 0.5);
  gl_Position = vec4(aPosition, 0.0, 1.0);
}`;

const NAVIGATION_LENS_FRAGMENT = `
precision highp float;
varying vec2 vUv;
uniform sampler2D uTexture;
uniform sampler2D uContent;
uniform vec4 uBox;
uniform float uRadius;
uniform vec4 uBar;
uniform float uBarRadius;
uniform vec4 uContentRect;
uniform float uHasContent;
uniform float uContentOnly;
uniform vec3 uContentColor;
uniform vec3 uSelectedContentColor;
uniform vec4 uActiveItem;
uniform vec4 uSourceRect;
uniform vec2 uTextureSize;
uniform vec4 uAdjust;
uniform float uHasSource;
uniform float uLift;
uniform float uVertical;
uniform float uDark;
uniform float uBlur;
uniform float uAntialias;
uniform float uSwitch;
uniform vec4 uSwitchTrack;
uniform vec3 uSwitchColor;
uniform float uSwitchRestSize;
uniform vec4 uRestFill;

vec3 backdrop(vec2 point) {
  vec3 ground = mix(vec3(0.98), vec3(0.04), uDark);
  if (uHasSource < 0.5) return ground;
  float scale = max(uSourceRect.z / uTextureSize.x, uSourceRect.w / uTextureSize.y);
  vec2 extent = uTextureSize * scale;
  vec2 origin = uSourceRect.xy + (uSourceRect.zw - extent) * 0.5;
  vec2 uv = (point - origin) / extent;
  vec2 halfTexel = 0.5 / uTextureSize;
  vec4 pixel = texture2D(uTexture, clamp(uv, halfTexel, 1.0 - halfTexel));
  vec3 color = mix(ground, pixel.rgb, pixel.a);
  float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
  color = mix(vec3(luma), color, uAdjust.z);
  color = (color - 0.5) * uAdjust.y + 0.5;
  color *= uAdjust.x;
  return mix(ground, clamp(color, 0.0, 1.0), uAdjust.w);
}

vec3 glass(vec2 point) {
  vec3 sharp = backdrop(point);
  vec3 frost = sharp * 0.25;
  frost += (backdrop(point + vec2(uBlur, 0.0)) + backdrop(point - vec2(uBlur, 0.0))
    + backdrop(point + vec2(0.0, uBlur)) + backdrop(point - vec2(0.0, uBlur))) * 0.125;
  frost += (backdrop(point + vec2(uBlur, uBlur)) + backdrop(point - vec2(uBlur, uBlur))
    + backdrop(point + vec2(uBlur, -uBlur)) + backdrop(point + vec2(-uBlur, uBlur))) * 0.0625;
  vec3 color = mix(sharp, frost, 0.72);
  vec2 centered = point - uBar.xy - uBar.zw * 0.5;
  vec2 q = abs(centered) - uBar.zw * 0.5 + uBarRadius;
  float distance = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - uBarRadius;
  float inside = 1.0 - smoothstep(-0.5, 0.5, distance);
  color = mix(sharp, mix(color, vec3(1.0 - uDark), 0.25), inside);
  float rim = (1.0 - smoothstep(0.0, 1.3, abs(distance))) * uLift * 0.16;
  return mix(color, vec3(1.0), rim);
}

vec4 content(vec2 point) {
  vec2 uv = (point - uContentRect.xy) / uContentRect.zw;
  if (uHasContent < 0.5 || any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) return vec4(0.0);
  vec4 pixel = texture2D(uContent, uv);
  bool selected = all(greaterThanEqual(point, uActiveItem.xy))
    && all(lessThanEqual(point, uActiveItem.xy + uActiveItem.zw));
  if (selected) pixel.rgb = uSelectedContentColor;
  else if (uLift > 0.02) pixel.rgb = uContentColor;
  return pixel;
}

void main() {
  vec2 size = uBox.zw;
  vec2 centered = (vUv - 0.5) * size;
  float halfMinor = min(size.x, size.y) * 0.5;
  if (uSwitch > 0.5) {
    float radial = length(centered);
    float distance = radial - halfMinor;
    float coverage = 1.0 - smoothstep(-uAntialias, uAntialias, distance);
    if (coverage <= 0.0) { gl_FragColor = vec4(0.0); return; }
    float inset = max(-distance, 0.0);
    vec2 normal = centered / max(radial, 0.001);
    float zoom = mix(1.0, uSwitchRestSize / uSwitchTrack.w, uLift);
    vec2 point = uBox.xy + size * 0.5 + centered / zoom;
    float bevel = (1.0 - smoothstep(0.0, min(5.5, halfMinor * 0.5), inset)) * uLift;
    float refractingSide = step(0.0, normal.x) + step(abs(normal.x), abs(normal.y));
    point += normal * bevel * 0.6 * min(refractingSide, 1.0);
    vec3 color = glass(point);
    float trackRadius = uSwitchTrack.w * 0.5;
    vec2 q = abs(point - uSwitchTrack.xy - uSwitchTrack.zw * 0.5)
      - uSwitchTrack.zw * 0.5 + trackRadius;
    float trackDistance = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - trackRadius;
    float inside = 1.0 - smoothstep(-uAntialias, uAntialias, trackDistance);
    color = mix(color, uSwitchColor, inside);
    float rim = (1.0 - smoothstep(0.0, 0.8, inset)) * uLift;
    float light = 0.5 + 0.5 * dot(normal, normalize(vec2(-0.6, -0.8)));
    color = mix(color, vec3(1.0), rim * (0.08 + light * 0.16));
    gl_FragColor = vec4(clamp(color, 0.0, 1.0) * coverage, coverage);
    return;
  }
  float radius = min(uRadius, halfMinor);
  vec2 q = abs(centered) - size * 0.5 + radius;
  vec2 corner = max(q, 0.0);
  vec2 cornerCube = corner * corner * corner;
  float cornerLength = pow(dot(cornerCube, corner), 0.25);
  float distance = cornerLength + min(max(q.x, q.y), 0.0) - radius;
  if (cornerLength > 0.001) {
    distance /= max(length(cornerCube) / (cornerLength * cornerLength * cornerLength), 0.001);
  }
  float coverage = 1.0 - smoothstep(-uAntialias, uAntialias, distance);
  if (coverage <= 0.0) { gl_FragColor = vec4(0.0); return; }
  float inset = max(-distance, 0.0);
  vec2 normal = q.x > 0.0 && q.y > 0.0
    ? normalize(cornerCube)
    : (q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0));
  normal *= vec2(centered.x < 0.0 ? -1.0 : 1.0, centered.y < 0.0 ? -1.0 : 1.0);
  float bevel = min(5.5, halfMinor * 0.5);
  vec2 shift = normal * 4.3 * uLift * smoothstep(0.0, bevel, inset)
    * (1.0 - smoothstep(bevel, halfMinor, inset));
  float facing = mix(abs(normal.y), abs(normal.x), uVertical);
  vec2 part = normal.yx * 3.25 * uLift
    * (0.6 + 0.4 * facing * max(1.0 - inset / 7.0, 0.0))
    * (1.0 - smoothstep(7.0, 10.0, inset));
  if (uContentOnly > 0.5) {
    float contentBevel = min(11.2, halfMinor * 0.5);
    float rise = 1.0 - clamp(inset / contentBevel, 0.0, 1.0);
    vec2 contentShift = -normal * min(14.0, halfMinor) * uLift * (1.0 - sqrt(max(0.0, 1.0 - rise * rise)));
    vec2 contentPoint = uBox.xy + vUv * size + contentShift;
    vec2 contentPart = part * (3.6 / 6.5);
    vec4 base = content(contentPoint);
    vec4 red = content(contentPoint + contentPart);
    vec4 blue = content(contentPoint - contentPart);
    float alpha = max(base.a, max(red.a, blue.a)) * coverage;
    vec3 color = vec3(red.r * red.a, base.g * base.a, blue.b * blue.a)
      * coverage * (1.0 + 0.33 * uDark * uLift);
    gl_FragColor = vec4(min(color, vec3(alpha)), alpha);
    return;
  }
  vec2 point = uBox.xy + vUv * size + shift;
  vec3 base = glass(point);
  vec3 red = glass(point + part);
  vec3 blue = glass(point - part);
  vec3 color = vec3(red.r, base.g, blue.b);
  color *= 1.0 + 0.33 * uDark * uLift;
  color *= 1.0 - 0.045 * (1.0 - facing) * exp(-inset / 3.0) * uLift;
  float shine = (0.12 + 0.2 * uLift) * facing * facing
    * (1.0 - smoothstep(0.0, 1.1, inset));
  color = mix(color, vec3(1.0), shine);
  color = mix(color, uRestFill.rgb, uRestFill.a * (1.0 - uLift));
  gl_FragColor = vec4(clamp(color, 0.0, 1.0) * coverage, coverage);
}`;

export function createNavigationLensRenderer(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext("webgl", { alpha: true, premultipliedAlpha: true, antialias: false });
  if (!gl) return null;
  const compile = (type: number, source: string) => {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.warn("Navigation lens shader:", gl.getShaderInfoLog(shader));
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  };
  const vertex = compile(gl.VERTEX_SHADER, NAVIGATION_LENS_VERTEX);
  const fragment = compile(gl.FRAGMENT_SHADER, NAVIGATION_LENS_FRAGMENT);
  if (!vertex || !fragment) {
    if (vertex) gl.deleteShader(vertex);
    if (fragment) gl.deleteShader(fragment);
    return null;
  }
  const program = gl.createProgram();
  if (!program) { gl.deleteShader(vertex); gl.deleteShader(fragment); return null; }
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.linkProgram(program);
  gl.deleteShader(vertex);
  gl.deleteShader(fragment);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) { gl.deleteProgram(program); return null; }
  const buffer = gl.createBuffer();
  const texture = gl.createTexture();
  const contentTexture = gl.createTexture();
  if (!buffer || !texture || !contentTexture) {
    if (buffer) gl.deleteBuffer(buffer);
    if (texture) gl.deleteTexture(texture);
    if (contentTexture) gl.deleteTexture(contentTexture);
    gl.deleteProgram(program);
    return null;
  }
  canvas.width = 256;
  canvas.height = 256;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const position = gl.getAttribLocation(program, "aPosition");
  gl.enableVertexAttribArray(position);
  gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 255]));
  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D, contentTexture);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 0]));
  const uniforms = Object.fromEntries(
    ["uTexture", "uContent", "uBox", "uRadius", "uBar", "uBarRadius", "uContentRect", "uHasContent", "uContentOnly",
      "uContentColor", "uSelectedContentColor", "uActiveItem", "uSourceRect", "uTextureSize", "uAdjust", "uHasSource", "uLift", "uVertical", "uDark", "uBlur", "uAntialias",
      "uSwitch", "uSwitchTrack", "uSwitchColor", "uSwitchRestSize", "uRestFill"]
      .map((name) => [name, gl.getUniformLocation(program, name)])
  );
  gl.uniform1i(uniforms.uTexture, 0);
  gl.uniform1i(uniforms.uContent, 1);
  let previousContent: HTMLCanvasElement | null = null;
  let previousSource: NavigationLensFrame["source"] = null;
  let previousKey = "";
  let sourceWidth = 1;
  let sourceHeight = 1;
  let textureReady = false;
  let cachedRectSource: NavigationLensFrame["source"] = null;
  let cachedRectViewport = "";
  let cachedSourceRect = { x: 0, y: 0, width: 1, height: 1 };

  return {
    draw(frame: NavigationLensFrame) {
      const source = frame.source;
      const key = source instanceof HTMLImageElement ? source.currentSrc : "";
      const width = source instanceof HTMLImageElement ? source.naturalWidth
        : source instanceof HTMLVideoElement ? source.videoWidth : source?.width ?? 0;
      const height = source instanceof HTMLImageElement ? source.naturalHeight
        : source instanceof HTMLVideoElement ? source.videoHeight : source?.height ?? 0;
      gl.useProgram(program);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      if (!frame.contentOnly && source && width > 0 && height > 0 &&
        (source !== previousSource || key !== previousKey || !(source instanceof HTMLImageElement))) {
        previousSource = source;
        previousKey = key;
        try {
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
          textureReady = gl.getError() === gl.NO_ERROR;
          sourceWidth = width;
          sourceHeight = height;
        } catch (error) {
          textureReady = false;
          console.warn("Navigation lens background:", error);
        }
      }
      if (frame.content && frame.content.canvas !== previousContent) {
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, contentTexture);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, frame.content.canvas);
        previousContent = frame.content.canvas;
      }
      const viewportKey = `${window.innerWidth}x${window.innerHeight}`;
      if (source !== cachedRectSource || viewportKey !== cachedRectViewport) {
        cachedRectSource = source;
        cachedRectViewport = viewportKey;
        const rect = source?.getBoundingClientRect();
        cachedSourceRect = {
          x: rect?.x ?? 0,
          y: rect?.y ?? 0,
          width: rect?.width || 1,
          height: rect?.height || 1,
        };
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.uniform4f(uniforms.uBox, frame.x, frame.y, frame.width, frame.height);
      gl.uniform1f(uniforms.uRadius, frame.radius);
      gl.uniform4f(uniforms.uBar, frame.bar.x, frame.bar.y, frame.bar.width, frame.bar.height);
      gl.uniform1f(uniforms.uBarRadius, frame.bar.radius);
      gl.uniform1f(uniforms.uHasContent, frame.content ? 1 : 0);
      gl.uniform1f(uniforms.uContentOnly, frame.contentOnly ? 1 : 0);
      gl.uniform3f(uniforms.uContentColor,
        parseInt(frame.contentColor.slice(1, 3), 16) / 255,
        parseInt(frame.contentColor.slice(3, 5), 16) / 255,
        parseInt(frame.contentColor.slice(5, 7), 16) / 255);
      gl.uniform3f(uniforms.uSelectedContentColor,
        parseInt(frame.selectedContentColor.slice(1, 3), 16) / 255,
        parseInt(frame.selectedContentColor.slice(3, 5), 16) / 255,
        parseInt(frame.selectedContentColor.slice(5, 7), 16) / 255);
      gl.uniform4f(uniforms.uActiveItem, frame.activeItem.x, frame.activeItem.y,
        frame.activeItem.width, frame.activeItem.height);
      gl.uniform4f(uniforms.uContentRect, frame.content?.x ?? 0, frame.content?.y ?? 0,
        frame.content?.width || 1, frame.content?.height || 1);
      gl.uniform4f(uniforms.uSourceRect, cachedSourceRect.x, cachedSourceRect.y,
        cachedSourceRect.width, cachedSourceRect.height);
      gl.uniform2f(uniforms.uTextureSize, sourceWidth, sourceHeight);
      gl.uniform4f(uniforms.uAdjust, frame.brightness / 100, frame.contrast / 100, frame.saturation / 100, frame.opacity / 100);
      gl.uniform1f(uniforms.uHasSource, source && textureReady ? 1 : 0);
      gl.uniform1f(uniforms.uLift, Math.max(0, Math.min(1, frame.lift)));
      gl.uniform1f(uniforms.uVertical, frame.vertical ? 1 : 0);
      gl.uniform1f(uniforms.uDark, frame.dark ? 1 : 0);
      gl.uniform1f(uniforms.uBlur, frame.blur);
      gl.uniform1f(uniforms.uAntialias, Math.max(frame.width, frame.height) / canvas.width);
      gl.uniform1f(uniforms.uSwitch, frame.switchTrack ? 1 : 0);
      const restFill = frame.restFill ?? [0, 0, 0, 0];
      gl.uniform4f(uniforms.uRestFill, restFill[0], restFill[1], restFill[2], restFill[3]);
      if (frame.switchTrack) {
        gl.uniform4f(uniforms.uSwitchTrack, frame.switchTrack.x, frame.switchTrack.y,
          frame.switchTrack.width, frame.switchTrack.height);
        gl.uniform3f(uniforms.uSwitchColor, ...frame.switchTrack.color);
        gl.uniform1f(uniforms.uSwitchRestSize, frame.switchTrack.restSize);
      }
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      gl.deleteTexture(texture);
      gl.deleteTexture(contentTexture);
      gl.deleteBuffer(buffer);
      gl.deleteProgram(program);
    },
  };
}

export type ChannelInspectionMode = "rgb" | "r" | "g" | "b" | "luma";

export type GpuLoupeParams = {
  exposureEv: number;
  shadowBoost: number;
  channelMode: ChannelInspectionMode;
  showClipping: boolean;
  showFocusPeaking: boolean;
};

export const DEFAULT_GPU_LOUPE_PARAMS: GpuLoupeParams = {
  exposureEv: 0,
  shadowBoost: 0,
  channelMode: "rgb",
  showClipping: false,
  showFocusPeaking: false,
};

export const MIN_EXPOSURE_EV = -2.0;
export const MAX_EXPOSURE_EV = 2.0;
export const MIN_SHADOW_BOOST = 0;
export const MAX_SHADOW_BOOST = 3;

export function clampExposureEv(value: number): number {
  if (!Number.isFinite(value)) return 0;
  const clamped = Math.max(MIN_EXPOSURE_EV, Math.min(MAX_EXPOSURE_EV, value));
  return Math.round(clamped * 4) / 4;
}

export function clampShadowBoost(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(MIN_SHADOW_BOOST, Math.min(MAX_SHADOW_BOOST, Math.round(value)));
}

export function channelModeIndex(mode: ChannelInspectionMode): number {
  switch (mode) {
    case "r":
      return 1;
    case "g":
      return 2;
    case "b":
      return 3;
    case "luma":
      return 4;
    default:
      return 0;
  }
}

export function isGpuLoupeActive(params: GpuLoupeParams): boolean {
  return (
    Math.abs(params.exposureEv) > 0.001 ||
    params.shadowBoost > 0 ||
    params.channelMode !== "rgb" ||
    params.showClipping ||
    params.showFocusPeaking
  );
}

export function hasTemporaryGradeAdjustment(params: Pick<GpuLoupeParams, "exposureEv" | "shadowBoost" | "channelMode">): boolean {
  return Math.abs(params.exposureEv) > 0.001 || params.shadowBoost > 0 || params.channelMode !== "rgb";
}

/**
 * Lightweight CSS filter approximation used only when WebGL2 is unavailable
 * (e.g. restricted headless test runners or legacy GPU drivers).
 */
export function fallbackLoupeFilterCss(
  params: Pick<GpuLoupeParams, "exposureEv" | "shadowBoost" | "channelMode">,
): string | undefined {
  const parts: string[] = [];
  const brightness = Math.pow(2, params.exposureEv * 0.65 + params.shadowBoost * 0.22);
  if (Math.abs(brightness - 1) > 0.01) {
    parts.push(`brightness(${brightness.toFixed(3)})`);
  }
  if (params.channelMode === "luma") {
    parts.push("grayscale(1)");
  }
  return parts.length > 0 ? parts.join(" ") : undefined;
}

const VERTEX_SHADER_SOURCE = `#version 300 es
precision highp float;

const vec2 POSITIONS[4] = vec2[4](
  vec2(-1.0, -1.0),
  vec2( 1.0, -1.0),
  vec2(-1.0,  1.0),
  vec2( 1.0,  1.0)
);

out vec2 v_uv;

void main() {
  vec2 pos = POSITIONS[gl_VertexID];
  // Flip Y so HTMLImageElement uploads with default UNPACK_FLIP_Y_WEBGL = false stay upright.
  v_uv = vec2((pos.x + 1.0) * 0.5, (1.0 - pos.y) * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}
`;

const FRAGMENT_SHADER_SOURCE = `#version 300 es
precision highp float;

uniform sampler2D u_image;
uniform vec2 u_texelSize;
uniform float u_exposureEv;
uniform float u_shadowBoost;
uniform int u_channelMode;
uniform int u_showClipping;
uniform int u_showFocusPeaking;

in vec2 v_uv;
out vec4 outColor;

vec3 srgbToLinear(vec3 c) {
  vec3 low = c / 12.92;
  vec3 high = pow((c + 0.055) / 1.055, vec3(2.4));
  return mix(low, high, step(vec3(0.04045), c));
}

vec3 linearToSrgb(vec3 c) {
  c = clamp(c, 0.0, 1.0);
  vec3 low = c * 12.92;
  vec3 high = 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055;
  return mix(low, high, step(vec3(0.0031308), c));
}

float lumaOf(vec3 rgb) {
  return dot(rgb, vec3(0.299, 0.587, 0.114));
}

vec3 applyTemporaryInspection(vec3 srgb) {
  vec3 lin = srgbToLinear(srgb);
  if (abs(u_exposureEv) > 0.001) {
    lin *= exp2(u_exposureEv);
  }
  if (u_shadowBoost > 0.001) {
    float lum = dot(lin, vec3(0.2126, 0.7152, 0.0722));
    // Smooth highlight-preserving shadow weight: strongest near 0, tapers off above midtones.
    float weight = 1.0 - smoothstep(0.02, 0.42, lum);
    lin *= mix(1.0, exp2(u_shadowBoost * 0.9), weight);
  }
  return linearToSrgb(lin);
}

void main() {
  vec4 sampled = texture(u_image, v_uv);
  vec3 graded = applyTemporaryInspection(sampled.rgb);
  vec3 displayColor = graded;

  if (u_channelMode == 1) {
    displayColor = vec3(graded.r);
  } else if (u_channelMode == 2) {
    displayColor = vec3(graded.g);
  } else if (u_channelMode == 3) {
    displayColor = vec3(graded.b);
  } else if (u_channelMode == 4) {
    displayColor = vec3(lumaOf(graded));
  }

  if (u_showClipping == 1) {
    if (graded.r >= 0.988 || graded.g >= 0.988 || graded.b >= 0.988) {
      displayColor = mix(displayColor, vec3(1.0, 0.345, 0.345), 0.78);
    } else if (graded.r <= 0.012 && graded.g <= 0.012 && graded.b <= 0.012) {
      displayColor = mix(displayColor, vec3(0.376, 0.698, 1.0), 0.78);
    }
  }

  if (u_showFocusPeaking == 1) {
    vec2 dx = vec2(u_texelSize.x, 0.0);
    vec2 dy = vec2(0.0, u_texelSize.y);

    float tl = lumaOf(texture(u_image, v_uv - dx - dy).rgb);
    float tc = lumaOf(texture(u_image, v_uv - dy).rgb);
    float tr = lumaOf(texture(u_image, v_uv + dx - dy).rgb);
    float ml = lumaOf(texture(u_image, v_uv - dx).rgb);
    float mr = lumaOf(texture(u_image, v_uv + dx).rgb);
    float bl = lumaOf(texture(u_image, v_uv - dx + dy).rgb);
    float bc = lumaOf(texture(u_image, v_uv + dy).rgb);
    float br = lumaOf(texture(u_image, v_uv + dx + dy).rgb);

    float gx = -tl + tr - 2.0 * ml + 2.0 * mr - bl + br;
    float gy = -tl - 2.0 * tc - tr + bl + 2.0 * bc + br;
    float mag = sqrt(gx * gx + gy * gy);
    // Equivalent to ~72/255 (~0.282) Sobel magnitude threshold used in CPU diagnostics.
    float peaking = smoothstep(0.26, 0.62, mag);
    if (peaking > 0.01) {
      displayColor = mix(displayColor, vec3(0.431, 0.831, 1.0), clamp(peaking * 0.88, 0.0, 0.92));
    }
  }

  outColor = vec4(displayColor, sampled.a);
}
`;

function compileShader(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader | null {
  const shader = gl.createShader(type);
  if (!shader) return null;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    gl.deleteShader(shader);
    return null;
  }
  return shader;
}

export class WebGL2LoupeRenderer {
  private readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly texture: WebGLTexture;
  private readonly vao: WebGLVertexArrayObject | null;
  private readonly maxTextureSize: number;
  private readonly uniforms: {
    image: WebGLUniformLocation | null;
    texelSize: WebGLUniformLocation | null;
    exposureEv: WebGLUniformLocation | null;
    shadowBoost: WebGLUniformLocation | null;
    channelMode: WebGLUniformLocation | null;
    showClipping: WebGLUniformLocation | null;
    showFocusPeaking: WebGLUniformLocation | null;
  };
  private uploadedKey: string | null = null;
  private textureWidth = 1;
  private textureHeight = 1;
  private disposed = false;

  private constructor(
    gl: WebGL2RenderingContext,
    program: WebGLProgram,
    texture: WebGLTexture,
    vao: WebGLVertexArrayObject | null,
  ) {
    this.gl = gl;
    this.program = program;
    this.texture = texture;
    this.vao = vao;
    const rawMax = Number(gl.getParameter(gl.MAX_TEXTURE_SIZE)) || 4096;
    this.maxTextureSize = Math.max(1024, Math.min(rawMax, 8192));
    this.uniforms = {
      image: gl.getUniformLocation(program, "u_image"),
      texelSize: gl.getUniformLocation(program, "u_texelSize"),
      exposureEv: gl.getUniformLocation(program, "u_exposureEv"),
      shadowBoost: gl.getUniformLocation(program, "u_shadowBoost"),
      channelMode: gl.getUniformLocation(program, "u_channelMode"),
      showClipping: gl.getUniformLocation(program, "u_showClipping"),
      showFocusPeaking: gl.getUniformLocation(program, "u_showFocusPeaking"),
    };
  }

  static create(canvas: HTMLCanvasElement): WebGL2LoupeRenderer | null {
    const gl = canvas.getContext("webgl2", {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
      powerPreference: "high-performance",
    });
    if (!gl) return null;

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERTEX_SHADER_SOURCE);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAGMENT_SHADER_SOURCE);
    if (!vs || !fs) {
      if (vs) gl.deleteShader(vs);
      if (fs) gl.deleteShader(fs);
      return null;
    }

    const program = gl.createProgram();
    if (!program) {
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      return null;
    }
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);

    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      gl.deleteProgram(program);
      return null;
    }

    const texture = gl.createTexture();
    if (!texture) {
      gl.deleteProgram(program);
      return null;
    }
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);

    const vao = gl.createVertexArray();
    return new WebGL2LoupeRenderer(gl, program, texture, vao);
  }

  isContextLost(): boolean {
    return this.disposed || this.gl.isContextLost();
  }

  uploadImage(image: HTMLImageElement, imageKey: string): boolean {
    if (this.isContextLost()) return false;
    if (!image.complete || image.naturalWidth < 2 || image.naturalHeight < 2) return false;
    if (this.uploadedKey === imageKey) return true;

    const gl = this.gl;
    const natW = image.naturalWidth;
    const natH = image.naturalHeight;

    let uploadSource: TexImageSource = image;
    let targetW = natW;
    let targetH = natH;

    if (natW > this.maxTextureSize || natH > this.maxTextureSize) {
      const ratio = this.maxTextureSize / Math.max(natW, natH);
      targetW = Math.max(2, Math.round(natW * ratio));
      targetH = Math.max(2, Math.round(natH * ratio));
      const scaled = document.createElement("canvas");
      scaled.width = targetW;
      scaled.height = targetH;
      const ctx = scaled.getContext("2d");
      if (!ctx) return false;
      ctx.drawImage(image, 0, 0, targetW, targetH);
      uploadSource = scaled;
    }

    try {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texture);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, uploadSource);
      this.uploadedKey = imageKey;
      this.textureWidth = targetW;
      this.textureHeight = targetH;
      return true;
    } catch {
      this.uploadedKey = null;
      return false;
    }
  }

  render(params: GpuLoupeParams): boolean {
    if (this.isContextLost() || !this.uploadedKey) return false;
    const gl = this.gl;
    const canvas = gl.canvas as HTMLCanvasElement;

    // Cap backing store to GPU texture size / 4096px for crispness without excess VRAM.
    const maxEdge = Math.min(this.maxTextureSize, 4096);
    const scale = Math.min(1, maxEdge / Math.max(this.textureWidth, this.textureHeight));
    const renderW = Math.max(2, Math.round(this.textureWidth * scale));
    const renderH = Math.max(2, Math.round(this.textureHeight * scale));
    if (canvas.width !== renderW || canvas.height !== renderH) {
      canvas.width = renderW;
      canvas.height = renderH;
    }

    gl.viewport(0, 0, renderW, renderH);
    gl.useProgram(this.program);
    if (this.vao) gl.bindVertexArray(this.vao);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    gl.uniform1i(this.uniforms.image, 0);
    gl.uniform2f(this.uniforms.texelSize, 1 / this.textureWidth, 1 / this.textureHeight);
    gl.uniform1f(this.uniforms.exposureEv, clampExposureEv(params.exposureEv));
    gl.uniform1f(this.uniforms.shadowBoost, clampShadowBoost(params.shadowBoost));
    gl.uniform1i(this.uniforms.channelMode, channelModeIndex(params.channelMode));
    gl.uniform1i(this.uniforms.showClipping, params.showClipping ? 1 : 0);
    gl.uniform1i(this.uniforms.showFocusPeaking, params.showFocusPeaking ? 1 : 0);

    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    return true;
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    if (!this.gl.isContextLost()) {
      if (this.vao) this.gl.deleteVertexArray(this.vao);
      this.gl.deleteTexture(this.texture);
      this.gl.deleteProgram(this.program);
    }
  }
}

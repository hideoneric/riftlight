const motionPreference = matchMedia('(prefers-reduced-motion: reduce)')
const overview = document.querySelector('.overview')
const hero = overview.querySelector('.hero')
const canvas = hero.querySelector('.orbit')
const tourDialog = document.querySelector('#tour')
const tourBackdrop = tourDialog.querySelector('.tour-backdrop')
const pitch = hero.querySelector('.pitch')
const preview = hero.querySelector('.app-preview')
const explore = hero.querySelector('.explore')
const timers = document.querySelector('.timers')

const vertex = `#version 300 es
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.);
  gl_Position = vec4(p, 0., 1.);
}`

const fragment = `#version 300 es
precision highp float;
uniform vec2 size, pointer;
uniform float time, progress;
out vec4 color;

mat2 rotate(float a) {
  float c = cos(a), s = sin(a);
  return mat2(c, s, -s, c);
}

float glow(float d, float width) {
  float x = d / width;
  return 1. / (1. + x*x);
}

// Sample a flowing strip of polished metal, including a fine rim and a moving reflection.
vec3 ribbon(float distance, float width, float phase, vec3 tint) {
  float x = distance / width;
  float edge = 1. - smoothstep(.94, 1., abs(x));
  float fold = x + .24 * sin(phase + 2. * x);
  float reflection = .65 * sin(phase * 1.7);
  float light = glow(fold - reflection, .28) + .36 * glow(fold + .85, .27);
  float shine = glow(fold - reflection, .052);
  float filament = pow(.5 + .5 * sin(x * 113. + 4. * sin(phase * 2. + x * 8.)), 8.);
  filament *= 1. - smoothstep(.01, .035, fwidth(x));
  float glass = glow(x + .92, .012) * (.6 + .4 * cos(phase * 3.));
  float rim = glow(distance - width, .0014);
  vec3 metal = tint * (light * (.53 + .34 * filament) + .022);
  metal += vec3(1.,.48,.46) * (shine * light * .41 + glass * .36);
  return metal * edge + (tint + .18) * rim * (.7 + .4 * sin(phase));
}

// Fast pinpoints travel with the orbit. Whole turns keep the angle seam invisible.
float sparks(vec2 n, float radius, float speed) {
  float band = radius * 380.;
  float seed = fract(sin(floor(band) * 317.) * 403.531);
  float angle = atan(n.y, n.x) * .15915494;
  float t = fract(angle * 4. + seed * 12. - speed * (.18 + .45 * seed));
  float trail = abs(t - .5) / (.003 + .008 * seed);
  return glow(trail, 1.) * glow(fract(band) - .5, .15) * seed * seed;
}

void main() {
  vec2 uv = gl_FragCoord.xy / size - .5;
  float aspect = size.x / size.y;
  float portrait = 1. - smoothstep(.55, 1.35, aspect);
  float spin = time * .52 + 6. * progress;
  vec2 p = uv - .032 * pointer;
  p.y -= p.x * (.46 - .24 * portrait + .08 * sin(time * .65) - .36 * progress);
  p.y *= 1. + .15 * portrait;
  p = rotate(.62 * sin(progress * 3.14159)) * p;
  p.x *= .65 - .24 * portrait + progress * .12;
  p = rotate(progress * 1.12) * p;
  float radius = length(p);
  vec2 n = p / max(radius, .0001);
  vec2 a = rotate(spin) * n;
  vec2 b = rotate(-time * .38 - 3. * progress) * n;
  float turn = sin(spin * .48 + p.x * 4. - p.y * 1.3);
  float wave = .032 * sin(6. * p.x + 3. * p.y + spin) + .027 * turn;
  float r = radius - .437 - wave - .038 * sin(progress * 3.14159);
  float phase = a.x * 3. - b.y * 1.65 + p.x * 2.8;
  float fold = .07 * sin(3. * b.y + phase * .35) + .052 * sin(p.x * 4. - time * .75);
  float highlight = pow(max(0., a.y), 6.) + pow(max(0., -b.x), 12.);
  vec3 red = vec3(1.,.011,.092);
  vec3 steel = vec3(.225,.247,.329);
  vec3 c = vec3(.027,.031,.047) + steel * .09 * (.5 + uv.y);
  c += red * glow(r, .09) * (.145 + .07 * turn);
  c += ribbon(r + fold * .5 + .044, .08, phase + 1.2, steel) * .48;
  c += ribbon(r - fold, .09 + .038 * a.y, phase, red) * .88;
  c += ribbon(r + fold * .7, .042, phase + 2., vec3(.64,.002,.04));
  float streak = r + .067 * sin(b.y * 3. + p.x * 3.9 - time * .7);
  c += red * (glow(streak, .029) * .46 + glow(streak, .007) * .77);
  c += vec3(1.,.28,.25) * glow(streak, .0016) * (.6 + highlight);
  c += vec3(1.,.35,.27) * glow(streak,.018) * highlight;
  c += vec3(1.,.44,.34) * (1.7 * sparks(n, radius, spin)) * smoothstep(.13, .3, radius);
  float width = mix(min(.35,.47 / aspect), .46, portrait);
  vec2 opening = uv / vec2(width, max(.18, 123. / size.y));
  float mask = smoothstep(.87, 1.63, length(opening));
  float top = 1. - smoothstep(.7, 1.5, length(vec2(uv.x / (.23 + portrait * .15), (uv.y - .30) / .105)));
  mask *= 1. - .94 * progress * top;
  c = min(c, vec3(1.)) + vec3(0., .14, .09) * max(0., c.r - 1.1);
  c = mix(vec3(.03,.033,.052),c,.055 + .945 * mask);
  c *= 1. - .32 * smoothstep(.23, .53, abs(uv.y));
  float noise = fract(52.982 * fract(dot(gl_FragCoord.xy, vec2(.06711, .005837))));
  color = vec4(c + (noise - .5) * .023, 1.);
}`

// A single full-screen triangle draws the orbit. CSS supplies a backdrop without WebGL.
function makeOrbit() {
  const gl = canvas.getContext('webgl2', { antialias: false, depth: false })
  if (!gl) return
  const program = gl.createProgram()
  for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
    gl.deleteShader(shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.warn(gl.getProgramInfoLog(program))
    return
  }
  gl.useProgram(program)
  const size = gl.getUniformLocation(program, 'size')
  const pointer = gl.getUniformLocation(program, 'pointer')
  const time = gl.getUniformLocation(program, 'time')
  const progress = gl.getUniformLocation(program, 'progress')
  return (seconds, x, y, scroll) => {
    gl.viewport(0, 0, canvas.width, canvas.height)
    gl.uniform2f(size, canvas.width, canvas.height)
    gl.uniform2f(pointer, x, y)
    gl.uniform1f(time, seconds)
    gl.uniform1f(progress, scroll)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
}

let paint = motionPreference.matches ? null : makeOrbit()
let elapsed = 0, lastFrame = 0, frameId, countdown
let aimX = 0, aimY = 0, panX = 0, panY = 0
let travel = 0, scrollProgress = 0
for (const area of [hero, tourDialog]) {
  area.addEventListener('pointermove', event => {
    if (event.pointerType !== 'mouse') return
    aimX = event.clientX / innerWidth * 2 - 1
    aimY = 1 - event.clientY / innerHeight * 2
  })
  area.addEventListener('pointerleave', () => { aimX = aimY = 0 })
}

function ease(start, end) {
  const t = Math.max(0, Math.min(1, (scrollProgress - start) / (end - start)))
  return t * t * (3 - 2 * t)
}

// Scrub both the shader and the app reveal with the native scroll position.
function compose() {
  scrollProgress = travel > 0 ? Math.max(0, Math.min(1, -overview.getBoundingClientRect().top / travel)) : 0
  hero.style.setProperty('--exit', ease(0, .35))
  hero.style.setProperty('--rise', ease(0, .68))
  hero.style.setProperty('--reveal', ease(.015, .84))
  preview.classList.toggle('settled', scrollProgress >= .84)
  pitch.inert = explore.inert = scrollProgress >= .31
  preview.inert = scrollProgress < .31
}

function resize() {
  overview.classList.toggle('staged', !motionPreference.matches)
  canvas.classList.toggle('still', !paint)
  explore.setAttribute('aria-label', motionPreference.matches ? 'Explore features' : 'Preview Riftlight')
  const { clientWidth: w, clientHeight: h } = canvas
  travel = overview.offsetHeight - hero.clientHeight
  const scale = Math.min(devicePixelRatio, 1.5, Math.sqrt(2300000 / (w * h)))
  canvas.width = Math.round(w * scale)
  canvas.height = Math.round(h * scale)
  compose()
  paint?.(elapsed, panX, panY, scrollProgress)
}

function draw(now) {
  frameId = requestAnimationFrame(draw)
  if (now - lastFrame < 15) return
  const dt = Math.min(now - lastFrame, 60) / 1000
  elapsed += dt
  lastFrame = now
  panX += (aimX - panX) * dt * 5
  panY += (aimY - panY) * dt * 5
  paint(elapsed, panX, panY, scrollProgress)
}

// Drive the same pinned reveal as a manual scroll, with time to see the app rotate into place.
function scrollToTour(onArrival) {
  const start = scrollY
  const duration = 1450 * (1 - scrollProgress)
  const controller = new AbortController()
  const { signal } = controller
  const cancel = () => controller.abort()
  for (const type of ['wheel', 'touchstart', 'pointerdown', 'keydown']) {
    window.addEventListener(type, cancel, { signal, passive: true })
  }
  motionPreference.addEventListener('change', cancel, { signal })

  const begin = performance.now()
  function advance(now) {
    if (signal.aborted) return
    const t = Math.max(0, Math.min(1, (now - begin) / duration))
    const fraction = t * t * (3 - 2 * t)
    window.scrollTo({ top: start + (travel - start) * fraction, behavior: 'instant' })
    if (t < 1) {
      requestAnimationFrame(advance)
      return
    }
    controller.abort()
    preview.focus({ preventScroll: true })
    onArrival()
  }
  requestAnimationFrame(advance)
}

explore.addEventListener('click', event => {
  if (!travel || event.ctrlKey || event.metaKey || event.shiftKey) return
  event.preventDefault()
  if (event.detail === 0) {
    document.addEventListener('scrollend', () => {
      if (document.activeElement === document.body) preview.focus({ preventScroll: true })
    }, { once: true })
  }
  window.scrollTo({ top: travel, behavior: 'smooth' })
})

window.addEventListener('scroll', compose, { passive: true })
window.addEventListener('resize', resize)
canvas.addEventListener('webglcontextrestored', () => {
  paint = makeOrbit()
  resize()
  syncEffects()
})
resize()

const objectives = Array.from(timers.querySelectorAll('span'), element => {
  const [minutes, seconds] = element.textContent.split(':').map(Number)
  return { element, duration: minutes * 60 + seconds }
})
let secondsPlayed = 0
function tick() {
  secondsPlayed++
  for (const { element, duration } of objectives) {
    const left = duration - secondsPlayed % (duration + 1)
    element.textContent = Math.floor(left / 60) + ':' + String(left % 60).padStart(2, '0')
  }
}

// Share one WebGL context and animation clock between the hero and the tour.
const visible = new Set()
function syncEffects() {
  const dialog = document.querySelector('dialog[open]')
  const inTour = dialog === tourDialog
  // Keep the orbit visible outside the opening window until it covers the viewport.
  const host = inTour && !tourDialog.classList.contains('expanding') ? tourBackdrop : hero
  if (canvas.parentElement !== host) {
    host.prepend(canvas)
    resize()
  }
  const enabled = !motionPreference.matches && !document.hidden
  if (paint && enabled && (inTour || (!dialog && visible.has(hero)))) {
    if (!frameId) {
      lastFrame = performance.now()
      frameId = requestAnimationFrame(draw)
    }
  } else {
    cancelAnimationFrame(frameId)
    frameId = null
  }
  if (enabled && !dialog && visible.has(timers)) {
    countdown ??= setInterval(tick, 1000)
  } else {
    clearInterval(countdown)
    countdown = null
  }
}
canvas.addEventListener('webglcontextlost', event => {
  event.preventDefault()
  paint = null
  canvas.classList.add('still')
  syncEffects()
})
const visibility = new IntersectionObserver(entries => {
  for (const { target, isIntersecting, intersectionRatio } of entries) {
    // At the Features anchor the last strip of the hero sits behind the navbar.
    if (isIntersecting && (target !== hero || intersectionRatio >= .2)) {
      visible.add(target)
      if (target.matches('.feature-art')) target.classList.add('in-view')
    } else visible.delete(target)
  }
  syncEffects()
}, { threshold: [0, .2] })
visibility.observe(hero)
document.querySelectorAll('.feature-art').forEach(art => visibility.observe(art))
document.addEventListener('visibilitychange', syncEffects)
const dialogs = new MutationObserver(syncEffects)
document.querySelectorAll('dialog').forEach(dialog => dialogs.observe(dialog, { attributeFilter: ['open'] }))
motionPreference.addEventListener('change', () => {
  if (!motionPreference.matches) paint ??= makeOrbit()
  resize()
  syncEffects()
})

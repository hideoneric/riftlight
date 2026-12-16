const menu = document.querySelector('.menu-button')
const navigation = document.querySelector('#navigation')
const links = navigation.querySelectorAll('a')
const features = document.querySelector('#features')
const faq = document.querySelector('#faq')
const header = document.querySelector('.site-header')

function setMenu(open) {
  menu.setAttribute('aria-expanded', open)
  menu.querySelector('use').setAttribute('href', open ? '#close' : '#menu')
  navigation.classList.toggle('open', open)
}

menu.addEventListener('click', event => {
  const open = !navigation.classList.contains('open')
  setMenu(open)
  if (open && event.detail === 0) links[0].focus()
})
navigation.addEventListener('focusout', event => {
  if (event.relatedTarget && !navigation.contains(event.relatedTarget) && event.relatedTarget !== menu) {
    setMenu(false)
  }
})
document.addEventListener('click', event => {
  if (navigation.classList.contains('open') && !menu.contains(event.target)) setMenu(false)
})
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && navigation.classList.contains('open')) {
    setMenu(false)
    menu.focus()
  }
})

function updateLocation() {
  header.classList.toggle('scrolled', hero.getBoundingClientRect().top < -12)
  const atBottom = window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 2
  const marker = Math.min(window.innerHeight * .4, 300)
  const featureTop = features.getBoundingClientRect().top
  let section = '#overview'
  if (featureTop < marker) section = '#features'
  if (faq.getBoundingClientRect().top < marker) section = '#faq'
  if (atBottom && window.scrollY > 0) {
    // On tall screens both anchors can reach the same scroll position.
    section = location.hash === '#features' && featureTop >= 0 ? '#features' : '#faq'
  }
  for (const link of links) {
    if (link.hash === section) link.setAttribute('aria-current', 'location')
    else link.removeAttribute('aria-current')
  }
}

window.addEventListener('scroll', updateLocation, { passive: true })
window.addEventListener('hashchange', updateLocation)
window.addEventListener('resize', updateLocation)
updateLocation()

const platforms = document.querySelectorAll('.platforms button')
function selectPlatform(platform) {
  for (const button of platforms) {
    const active = platform === button.dataset.platform
    button.setAttribute('aria-pressed', active)
    document.getElementById(button.dataset.platform + '-build').hidden = !active
  }
}

for (const button of platforms) {
  button.addEventListener('click', () => selectPlatform(button.dataset.platform))
}
for (const button of document.querySelectorAll('[data-open]')) {
  button.addEventListener('click', () => {
    if (navigation.classList.contains('open') && navigation.contains(button)) menu.focus()
    if (button.dataset.open === 'downloads') {
      selectPlatform(button.dataset.platform || (navigator.platform.startsWith('Mac') ? 'mac' : 'windows'))
    }
    document.getElementById(button.dataset.open).showModal()
  })
}
for (const dialog of document.querySelectorAll('dialog')) {
  dialog.querySelector('.close').addEventListener('click', () => dialog.close())
  dialog.addEventListener('click', event => {
    if (event.target !== dialog) return
    const { left, right, top, bottom } = dialog.getBoundingClientRect()
    if (event.clientX < left || event.clientX > right || event.clientY < top || event.clientY > bottom) {
      dialog.close()
    }
  })
}

// Frame each chapter and its two details in an 800 × 500 coordinate system.
// The source images are twice this size. The frame keeps their 16:10 ratio.
const slides = [
  {
    file: 'champ_select', title: 'Champion select', frame: [130, 41, 534],
    points: [
      ['Pick a build', 'More players pick AP for Ahri here, but poke wins 53% of games compared with 49% for AP.', [142, 79, 165, 121]],
      ['Import on lock-in', 'Choose which runes, summoner spells and items Riftlight sends to League when you lock in.', [330, 86, 332, 220]],
    ],
  },
  {
    file: 'champion_detail', title: 'Champion builds', frame: [127, 128, 546],
    points: [
      ['See who plays it', 'Compare popular ranked builds with the setups that Ahri specialists use in mid lane.', [141, 222, 164, 222]],
      ['Plan your purchases', 'Check which items to buy first and which ones to swap in for a specific matchup.', [540, 291, 118, 155]],
    ],
  },
  {
    file: 'champion_counters', title: 'Lane matchups', frame: [117, 100, 566],
    points: [
      ['Find a favorable pick', 'Ahri wins 61% of these games against Jinx. Check the match count next to each win rate.', [131, 161, 268, 155]],
      ['Scout a tough lane', 'Looking for a ban? See which opponents give Ahri the most trouble at your rank.', [399, 161, 270, 155]],
    ],
  },
  {
    file: 'tier_list', title: 'Tier lists', frame: [116, 100, 568],
    points: [
      ['Narrow the field', 'Filter by queue, role, rank and region. Here the list covers Emerald and above worldwide.', [130, 102, 438, 59]],
      ['Compare the top picks', 'Scan the S and A tiers, then open a champion to check builds and counters.', [132, 160, 306, 199]],
    ],
  },
  {
    file: 'live_game', title: 'Live game', frame: [113, 41, 574],
    points: [
      ['Check team damage', 'Your team deals 52% physical and 39% magic damage. Compare both teams before buying defenses.', [132, 45, 266, 38]],
      ['Read player cards', 'Check champion mastery, win rate and KDA for each player while the match loads.', [245, 84, 206, 177]],
    ],
  },
  {
    file: 'overlays', title: 'Live overlays', frame: [174, 40, 616],
    points: [
      ['Time the next objective', 'Set reminders for Baron and dragon so you know when to leave lane and set up vision.', [243, 63, 149, 169]],
      ['Track your pace', 'Compare your CS, gold per minute and KDA with other players at your rank as you play.', [243, 241, 149, 170]],
    ],
  },
  {
    file: 'home', title: 'Your profile', frame: [116, 41, 568],
    points: [
      ['Follow your climb', 'See how your LP changes after each ranked game, alongside your current rank and win rate.', [135, 114, 157, 151]],
      ['Revisit a match', 'Check the items you bought and how you performed. Open any match for the full breakdown.', [299, 112, 368, 108]],
    ],
  },
  {
    file: 'match_detail', title: 'Match analysis', frame: [114, 41, 572],
    points: [
      ['Spot a weak phase', 'Lux scored 97 for farming in lane and 78 in mid game. That drop tells you where to start your review.', [148, 125, 152, 206]],
      ['Review your farming', 'The white line tracks your minion kills. Compare it with the green rank average to see when you pulled ahead.', [305, 191, 354, 168]],
    ],
  },
]

const tour = document.querySelector('#tour')
const screenImage = tour.querySelector('.screen')
const frame = tour.querySelector('.screen-frame')
const detail = tour.querySelector('.detail')
const zoom = tour.querySelector('.zoom')
const steps = tour.querySelector('.steps')
const playback = tour.querySelector('.playback')
const points = tour.querySelectorAll('.points button')
const counter = tour.querySelector('.counter')
const title = tour.querySelector('.caption h3')
let current = 0, point = 0, progress

const percent = n => n * 100 + '%'
const numberLabel = n => String(n).padStart(2, '0')
const imagePath = slide => 'assets/tour/' + slide.file + '.webp'

// Overlay the exact same pixels as the screenshot before lifting the panel.
function crop(image, [x, y, width, height]) {
  image.style.width = percent(800 / width)
  image.style.left = percent(-x / width)
  image.style.top = percent(-y / height)
}

function focusPanel() {
  const slide = slides[current]
  const [left, top, width] = slide.frame
  const height = width / 1.6
  const region = slide.points[point][2]
  const [x, y, w, h] = region
  const scale = Math.min(.95 * width / w, .94 * height / h, Math.max(1.27, 1280 / frame.clientWidth))
  // Expand around the panel center, keeping the whole detail inside the frame.
  function place(start, size, limit) {
    const inset = limit * .023
    return Math.max(inset, Math.min(start - size * (scale - 1) / 2, limit - size * scale - inset))
  }
  const targetX = place(x - left, w, width)
  const targetY = place(y - top, h, height)
  Object.assign(detail.style, {
    left: percent(targetX / width), top: percent(targetY / height),
    width: percent(w * scale / width), height: percent(h * scale / height),
  })
  crop(detail.firstElementChild, region)
  const dx = percent((x - left - targetX) / (w * scale))
  const dy = percent((y - top - targetY) / (h * scale))
  detail.style.setProperty('--origin', 'translate(' + dx + ',' + dy + ') scale(' + 1 / scale + ')')
}

function centerStep(animate = false) {
  const step = steps.children[current]
  steps.scrollTo({
    left: step.offsetLeft + (step.offsetWidth - steps.clientWidth) / 2,
    behavior: animate ? 'smooth' : 'instant',
  })
}

function setPlaying(playing) {
  if (playing && progress.playState === 'finished') return showSlide(0, 0, true)
  if (playing) progress.play()
  else if (progress?.playState === 'running') progress.pause()
  playback.title = playing ? 'Pause tour' : progress.playState === 'finished' ? 'Replay tour' : 'Play tour'
  playback.setAttribute('aria-label', playback.title)
  playback.querySelector('use').setAttribute('href', playing ? '#pause' : '#play')
}

function showSlide(index, focus = 0, play = false) {
  progress?.cancel()
  const changed = index !== current || !screenImage.hasAttribute('src')
  const direction = index < current ? -1 : 1
  const reduce = motionPreference.matches
  // Return the previous panel to the screenshot as the next one comes forward.
  if (!changed && focus !== point && !reduce) {
    const previous = detail.cloneNode(true)
    frame.append(previous)
    previous.animate([
      { opacity: 1, transform: 'none' },
      { opacity: 0, transform: 'var(--origin)' },
    ], { duration: 260, easing: 'ease-out' }).onfinish = () => previous.remove()
  }
  current = (index + slides.length) % slides.length
  point = focus
  const slide = slides[current]
  const [x, y, w] = slide.frame
  if (changed) {
    screenImage.src = detail.firstElementChild.src = imagePath(slide)
    screenImage.alt = 'Riftlight, ' + slide.title
    crop(screenImage, [x, y, w, w / 1.6])
    counter.textContent = numberLabel(current + 1) + ' / ' + numberLabel(slides.length)
    title.textContent = slide.title
  }
  points.forEach((button, i) => {
    const [label, caption] = slide.points[i]
    button.firstElementChild.textContent = label
    button.lastElementChild.textContent = caption
    button.setAttribute('aria-expanded', point === i)
  })
  focusPanel()

  const step = steps.children[current]
  steps.querySelector('[aria-current]')?.removeAttribute('aria-current')
  step.setAttribute('aria-current', 'step')
  if (changed) centerStep(!reduce)

  detail.getAnimations().forEach(animation => animation.cancel())
  if (!reduce) {
    if (changed) {
      frame.animate([
        { opacity: 0, transform: 'perspective(1200px) translateX(' + direction * 38 + 'px) rotateY(' + direction * -7 + 'deg) scale(.96)' },
        { opacity: 1, transform: 'none' },
      ], { duration: 540, easing: 'cubic-bezier(.16,1,.3,1)' })
      title.parentElement.animate([
        { opacity: 0, translate: '0 14px' },
        { opacity: 1, translate: '0 0' },
      ], { duration: 440, easing: 'ease-out' })
    }
    detail.animate([
      { opacity: 0, transform: 'var(--origin)' },
      { opacity: 1, transform: 'none' },
    ], { delay: changed ? 410 : 100, duration: 610, fill: 'backwards', easing: 'cubic-bezier(.18,.84,.2,1)' })
  }

  // The illuminated portion of each thumbnail doubles as the playback clock.
  progress = step.querySelector('i').animate({
    transform: ['scaleX(' + point / 2 + ')', 'scaleX(' + (point + 1) / 2 + ')'],
  }, { duration: 5600, fill: 'both' })
  progress.onfinish = event => {
    if (!tour.open || event.target !== progress) return
    if (point === 0) showSlide(current, 1, true)
    else if (current < slides.length - 1) showSlide(current + 1, 0, true)
    else setPlaying(false)
  }
  setPlaying(play)
}

function setZoom(active) {
  if (active) setPlaying(false)
  tour.classList.toggle('zoomed', active)
  zoom.setAttribute('aria-pressed', active)
  zoom.title = active ? 'Back to tour' : 'View full screenshot'
  zoom.setAttribute('aria-label', zoom.title)
  zoom.querySelector('span').textContent = active ? 'Back to tour' : 'Full view'
  frame.classList.remove('native-size')
  frame.scrollTo(0, 0)
  frame.setAttribute('aria-label', active ? 'Zoom in' : 'View full screenshot')
  if (active) frame.focus({ preventScroll: true })
  else if (tour.open) {
    focusPanel()
    centerStep()
  }
}

zoom.addEventListener('click', () => setZoom(!tour.classList.contains('zoomed')))
frame.addEventListener('keydown', event => {
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    frame.click()
  }
})
frame.addEventListener('click', event => {
  if (!tour.classList.contains('zoomed')) return setZoom(true)
  const rect = screenImage.getBoundingClientRect()
  const enlarged = frame.classList.toggle('native-size')
  frame.setAttribute('aria-label', enlarged ? 'Zoom out' : 'Zoom in')
  if (enlarged) {
    const x = event.detail ? (event.clientX - rect.left) / rect.width : .5
    const y = event.detail ? (event.clientY - rect.top) / rect.height : .5
    frame.scrollTo(frame.scrollWidth * x - frame.clientWidth / 2, frame.scrollHeight * y - frame.clientHeight / 2)
  }
})

let swipe
frame.addEventListener('touchstart', event => {
  swipe = event.touches.length === 1 && !tour.classList.contains('zoomed') ? event.touches[0] : null
}, { passive: true })
frame.addEventListener('touchend', event => {
  if (!swipe) return
  const end = event.changedTouches[0]
  const dx = end.clientX - swipe.clientX
  const dy = end.clientY - swipe.clientY
  if (Math.abs(dx) > Math.max(45, Math.abs(dy))) {
    showSlide(current + (dx < 0 ? 1 : -1))
  } else if (event.cancelable && Math.hypot(dx, dy) < 8) {
    // A quick tap after a swipe can lose its synthetic click during the transition.
    event.preventDefault()
    setZoom(true)
  }
})

slides.forEach((slide, index) => {
  const step = document.createElement('button')
  step.setAttribute('aria-label', slide.title)
  step.innerHTML = '<span><img alt="" loading="lazy" decoding="async"><i></i></span>' + slide.title
  step.querySelector('img').src = imagePath(slide)
  step.addEventListener('click', () => showSlide(index))
  steps.append(step)
})
points.forEach((button, i) => button.addEventListener('click', () => {
  if (i === point) setPlaying(false)
  else showSlide(current, i)
}))

for (const button of document.querySelectorAll('[data-tour]')) {
  button.addEventListener('click', () => {
    const start = button.dataset.tour
    tour.showModal()
    showSlide(start === 'play' ? 0 : slides.findIndex(slide => slide.file === start), 0, start === 'play')
  })
}

playback.addEventListener('click', () => setPlaying(progress.playState !== 'running'))
document.addEventListener('visibilitychange', () => {
  if (tour.open && document.hidden) setPlaying(false)
})
tour.querySelector('.previous').addEventListener('click', () => showSlide(current - 1))
tour.querySelector('.next').addEventListener('click', () => showSlide(current + 1))
tour.addEventListener('keydown', event => {
  if (tour.classList.contains('zoomed')) return
  if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
    event.preventDefault()
    showSlide(current + (event.key === 'ArrowRight' ? 1 : -1))
  }
})
tour.addEventListener('cancel', event => {
  if (tour.classList.contains('zoomed')) {
    event.preventDefault()
    setZoom(false)
    zoom.focus()
  }
})
tour.addEventListener('close', () => {
  progress?.cancel()
  if (tour.classList.contains('zoomed')) setZoom(false)
  screenImage.removeAttribute('src')
})
new ResizeObserver(() => {
  if (tour.open && !tour.classList.contains('zoomed')) {
    focusPanel()
    centerStep()
  }
}).observe(tour)

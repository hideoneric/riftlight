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

const slides = [
  ['champ_select', 'Champion select', 'Pick a build and choose which runes, items, and summoner spells to import when you lock in.'],
  ['champion_detail', 'Champion builds', 'Compare popular setups with builds from pros and one-tricks for your role.'],
  ['champion_counters', 'Lane matchups', 'Check which champions your pick struggles against and which matchups favor you.'],
  ['tier_list', 'Tier lists', 'Compare champions by role, rank, region, and game mode.'],
  ['live_game', 'Live game', 'See ranks, champion mastery, and recent results for both teams.'],
  ['overlays', 'Live overlays', 'Choose which timers, skill upgrades, and performance benchmarks appear in game.'],
  ['home', 'Your profile', 'Follow your LP history, recent matches, and win rates on your most played champions.'],
  ['match_detail', 'Match analysis', 'Compare your farming pace with players at your rank and review the scoreboard.'],
]

const tour = document.querySelector('#tour')
const screenImage = tour.querySelector('.screen')
const frame = tour.querySelector('.screen-frame')
const zoom = tour.querySelector('.zoom')
const steps = tour.querySelector('.steps')
const playback = tour.querySelector('.playback')
let current = 0
let progress

function showSlide(index) {
  progress?.cancel()
  progress = null
  setZoom(false)
  current = (index + slides.length) % slides.length
  const [file, title, caption] = slides[current]
  screenImage.src = 'assets/tour/' + file + '.webp'
  screenImage.alt = 'Riftlight, ' + title
  tour.querySelector('.caption h3').textContent = title
  tour.querySelector('.caption p').textContent = caption
  tour.querySelector('.counter').textContent = (current + 1) + ' / ' + slides.length
  steps.querySelector('[aria-current]')?.removeAttribute('aria-current')
  steps.children[current].setAttribute('aria-current', 'step')
  if (tour.open && !motionPreference.matches) {
    screenImage.animate({ opacity: [.35, 1] }, 280)
    tour.querySelector('.caption').animate({ opacity: [0, 1], translate: ['0 6px', '0 0'] }, 240)
  }
}

function setPlaying(playing) {
  if (playing) {
    setZoom(false)
    if (progress?.playState === 'finished') showSlide(0)
    if (progress) progress.play()
    else {
      // The playhead is also the clock, so pausing preserves the remaining time.
      const bar = steps.children[current].firstElementChild
      progress = bar.animate({ transform: ['scaleX(0)', 'scaleX(1)'] }, 4500)
      progress.onfinish = () => {
        if (!tour.open) return
        if (current === slides.length - 1) {
          setPlaying(false)
          return
        }
        showSlide(current + 1)
        setPlaying(true)
      }
    }
  } else if (progress?.playState === 'running') {
    progress.pause()
  }
  playback.setAttribute('aria-label', playing ? 'Pause tour' : 'Play tour')
  playback.querySelector('use').setAttribute('href', playing ? '#pause' : '#play')
}

function seek(index) {
  setPlaying(false)
  showSlide(index)
}

function setZoom(active, x = .5, y = .4) {
  zoom.setAttribute('aria-pressed', active)
  frame.classList.toggle('zoomed', active)
  if (active) {
    setPlaying(false)
    frame.tabIndex = 0
    frame.scrollTo(frame.scrollWidth * x - frame.clientWidth / 2, frame.scrollHeight * y - frame.clientHeight / 2)
    frame.focus({ preventScroll: true })
  } else {
    frame.removeAttribute('tabindex')
  }
}

zoom.addEventListener('click', () => setZoom(!frame.classList.contains('zoomed')))
screenImage.addEventListener('click', event => {
  setZoom(!frame.classList.contains('zoomed'), event.offsetX / screenImage.width, event.offsetY / screenImage.height)
})

slides.forEach(([, title], index) => {
  const step = document.createElement('button')
  step.append(document.createElement('span'))
  step.title = title
  step.setAttribute('aria-label', title)
  step.addEventListener('click', () => seek(index))
  steps.append(step)
})

for (const button of document.querySelectorAll('[data-tour]')) {
  button.addEventListener('click', () => {
    const start = button.dataset.tour
    showSlide(start === 'play' ? 0 : slides.findIndex(([file]) => file === start))
    tour.showModal()
    setPlaying(start === 'play')
  })
}

playback.addEventListener('click', () => setPlaying(progress?.playState !== 'running'))
tour.querySelector('.previous').addEventListener('click', () => seek(current - 1))
tour.querySelector('.next').addEventListener('click', () => seek(current + 1))
tour.addEventListener('keydown', event => {
  if (event.target === frame) return
  if (event.key === 'ArrowRight') seek(current + 1)
  if (event.key === 'ArrowLeft') seek(current - 1)
})
tour.addEventListener('close', () => setPlaying(false))

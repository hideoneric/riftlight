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
  ['champ_select', 'Champion select', 'Import your runes, items and spells the moment you lock in.'],
  ['champion_detail', 'Champion builds', 'Compare popular builds with the ones champion specialists use.'],
  ['champion_counters', 'Lane matchups', 'See who your champion beats and who to ban.'],
  ['tier_list', 'Tier lists', 'Find the strongest picks for your role, rank and region.'],
  ['live_game', 'Live game', 'Check mastery and win rates for both teams as the match loads.'],
  ['overlays', 'Live overlays', 'Track objectives and compare your farming pace in game.'],
  ['home', 'Your profile', 'Follow your LP history and revisit recent matches.'],
  ['match_detail', 'Match analysis', 'Compare your CS with players at your rank, minute by minute.'],
]

const tour = document.querySelector('#tour')
const deck = tour.querySelector('.deck')
const steps = tour.querySelector('.steps')
const caption = tour.querySelector('.caption')
let current = 0
let progress

// A fast close, reopen or slide change should take over from the entrance immediately.
function cancelExpansion() {
  if (!tour.classList.contains('expanding')) return
  for (const animation of tour.getAnimations({ subtree: true })) animation.cancel()
  tour.classList.remove('expanding')
  syncEffects()
}

function showSlide(index, delay = 0) {
  cancelExpansion()
  const count = slides.length
  current = (index + count) % count
  const [, title, description] = slides[current]
  caption.querySelector('h2').textContent = title
  caption.querySelector('p').textContent = description
  if (!motionPreference.matches) {
    caption.animate({ opacity: [0, 1], translate: ['0 8px', '0 0'] },
      { duration: 280, delay: delay / 2, fill: 'backwards', easing: 'ease-out' })
  }

  slides.forEach((_, i) => {
    // Use the nearest position on either side, including across the loop boundary.
    const distance = (i - current + count) % count
    const offset = distance > count / 2 ? distance - count : distance
    const card = deck.children[i]
    card.dataset.offset = offset
    card.disabled = offset === 0 || Math.abs(offset) > 2
    card.setAttribute('aria-hidden', Math.abs(offset) > 2)
  })

  progress?.cancel()
  steps.querySelector('[aria-current]')?.removeAttribute('aria-current')
  const step = steps.children[current]
  step.setAttribute('aria-current', 'step')
  progress = step.firstElementChild.animate(
    { transform: ['scaleX(0)', 'scaleX(1)'] },
    { duration: 3200, delay, fill: 'both' },
  )
  progress.onfinish = event => {
    if (tour.open && event.target === progress) showSlide(current + 1)
  }
}

function createCards() {
  slides.forEach(([file, title], index) => {
    const card = document.createElement('button')
    card.className = 'tour-card'
    card.tabIndex = -1
    card.setAttribute('aria-label', title)
    card.innerHTML = '<picture><source type="image/avif"><img alt="" draggable="false"></picture>'
    card.querySelector('source').srcset = 'assets/tour/' + file + '.avif?v=2'
    card.querySelector('img').src = 'assets/tour/' + file + '.webp?v=2'
    card.addEventListener('click', () => showSlide(index))
    deck.append(card)

    const step = document.createElement('button')
    step.title = title
    step.setAttribute('aria-label', title)
    step.append(document.createElement('i'))
    step.addEventListener('click', () => showSlide(index))
    steps.append(step)
  })
}

function openTour(button) {
  const start = slides.findIndex(([file]) => file === button.dataset.tour)
  const expand = button === preview && preview.classList.contains('settled') && !motionPreference.matches
  const image = expand && preview.querySelector('img').getBoundingClientRect()
  const bounds = expand && hero.getBoundingClientRect()
  const duration = expand ? 820 : 0
  showSlide(Math.max(0, start), duration)
  tour.classList.toggle('expanding', expand)
  tour.showModal()
  if (!expand) return

  // Align the moving background with the full-screen tour without scrolling the page.
  hero.style.setProperty('--tour-offset', `${-bounds.top}px`)
  hero.style.setProperty('--tour-scale', tour.clientHeight / bounds.height)

  // Match the screenshot under the dialog, including the center crop on phones.
  const target = deck.getBoundingClientRect()
  const x = image.left + image.width / 2 - target.left - target.width / 2
  const y = image.top + image.height / 2 - target.top - target.height / 2
  const scale = Math.max(image.width / target.width, image.height / target.height)
  const easing = 'cubic-bezier(.22,.75,.2,1)'
  // Widen the cropped phone screenshot without clipping its shadow or the backdrop.
  const width = image.width / scale
  if (width < target.width - 1) {
    deck.children[current].animate({ width: [`${width}px`, '100%'] }, { duration: 620, easing })
  }
  const zoom = deck.animate([
    { transform: `translate(${x}px, ${y}px) scale(${scale})`, easing: 'ease-out' },
    { transform: `translate(${x * .5}px, ${y * .5}px) scale(${scale * 1.12})`, offset: .28, easing },
    { transform: 'none' },
  ], duration)
  zoom.onfinish = () => {
    tour.classList.remove('expanding')
    syncEffects()
  }
  for (const card of deck.querySelectorAll('.tour-card:enabled')) {
    card.animate([{ offset: 0, transform: 'translate(0, 0) scale(.5)', opacity: 0 }],
      { duration: 510, delay: 310, easing, fill: 'backwards' })
  }
}

for (const button of document.querySelectorAll('[data-tour]')) {
  button.addEventListener('click', () => {
    if (!deck.childElementCount) createCards()
    if (button.dataset.tour === 'play' && travel > 0 && !motionPreference.matches) {
      scrollToTour(() => openTour(preview))
    } else {
      openTour(button)
    }
  })
}

tour.querySelector('.tour-header a').addEventListener('click', () => tour.close())
tour.querySelector('.previous').addEventListener('click', () => showSlide(current - 1))
tour.querySelector('.next').addEventListener('click', () => showSlide(current + 1))
tour.addEventListener('keydown', event => {
  if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
    event.preventDefault()
    showSlide(current + (event.key === 'ArrowRight' ? 1 : -1))
  }
})

let swipe
deck.addEventListener('touchstart', event => {
  swipe = event.touches.length === 1 ? event.touches[0] : null
}, { passive: true })
deck.addEventListener('touchend', event => {
  if (!swipe) return
  const end = event.changedTouches[0]
  const dx = end.clientX - swipe.clientX
  if (Math.abs(dx) > Math.max(38, Math.abs(end.clientY - swipe.clientY))) {
    if (event.cancelable) event.preventDefault()
    showSlide(current + (dx < 0 ? 1 : -1))
  }
})

document.addEventListener('visibilitychange', () => {
  if (!tour.open) return
  if (document.hidden) progress.pause()
  else progress.play()
})
tour.addEventListener('close', () => {
  progress.cancel()
  cancelExpansion()
})

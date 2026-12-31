import { useImperativeHandle, useLayoutEffect, useRef, useState, type ComponentProps } from 'react'

function bindThumb(view: HTMLDivElement, thumb: HTMLDivElement, signal: AbortSignal) {
  const vertical = thumb.dataset.axis === 'y'
  const offset = vertical ? 'scrollTop' : 'scrollLeft'
  const coordinate = vertical ? 'clientY' : 'clientX'
  let scale = 0
  let position = view[offset]
  let timer: number | undefined
  let drag: { id: number; start: number; position: number } | undefined

  thumb.addEventListener('pointerdown', event => {
    if (event.button !== 0 || drag || !scale) return
    event.preventDefault()
    thumb.setPointerCapture(event.pointerId)
    drag = { id: event.pointerId, start: event[coordinate], position: view[offset] }
    thumb.toggleAttribute('data-dragging', true)
  }, { signal })
  thumb.addEventListener('pointermove', event => {
    if (drag?.id === event.pointerId) {
      view[offset] = drag.position + (event[coordinate] - drag.start) / scale
    }
  }, { signal })
  thumb.addEventListener('lostpointercapture', event => {
    if (drag?.id !== event.pointerId) return
    drag = undefined
    thumb.removeAttribute('data-dragging')
  }, { signal })
  signal.addEventListener('abort', () => clearTimeout(timer))

  function move() {
    position = view[offset]
    const pixels = position * scale
    thumb.style.translate = vertical ? `0 ${pixels}px` : `${pixels}px 0`
  }

  return {
    resize(size: number, total: number, corner: boolean) {
      const track = size - 4 - (corner ? 10 : 0)
      thumb.hidden = total <= size || track <= 0
      if (thumb.hidden) {
        if (drag) thumb.releasePointerCapture(drag.id)
        clearTimeout(timer)
        thumb.removeAttribute('data-scrolling')
        return
      }
      const length = Math.min(track, Math.max(20, track * size / total))
      scale = (track - length) / (total - size)
      thumb.style[vertical ? 'height' : 'width'] = `${length}px`
      move()
    },
    scroll() {
      if (thumb.hidden || view[offset] === position) return
      move()
      thumb.toggleAttribute('data-scrolling', true)
      clearTimeout(timer)
      timer = window.setTimeout(() => thumb.removeAttribute('data-scrolling'), 450)
    },
  }
}

export function ScrollArea({ children, className = '', ref, tabIndex, ...props }: ComponentProps<'div'>) {
  const [scrollable, setScrollable] = useState(false)
  const viewport = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const horizontal = useRef<HTMLDivElement>(null)
  const vertical = useRef<HTMLDivElement>(null)
  useImperativeHandle(ref, () => viewport.current!, [])

  useLayoutEffect(() => {
    const view = viewport.current!
    const body = content.current!
    const x = horizontal.current!
    const y = vertical.current!
    const events = new AbortController()
    const { signal } = events
    const horizontalBar = bindThumb(view, x, signal)
    const verticalBar = bindThumb(view, y, signal)
    let rtl = false

    // Measure the content alone: the old thumb bounds can outlive a viewport resize.
    const observer = new ResizeObserver(() => {
      const width = view.clientWidth
      const height = view.clientHeight
      const totalWidth = body.scrollWidth
      const totalHeight = body.scrollHeight
      rtl = getComputedStyle(view).direction === 'rtl'
      x.style.bottom = `${-height}px`
      horizontalBar.resize(width, totalWidth, totalHeight > height)
      verticalBar.resize(height, totalHeight, totalWidth > width)
      setScrollable(!x.hidden || !y.hidden)
    })
    observer.observe(view)
    observer.observe(body)

    function proximity(event: PointerEvent) {
      if (event.pointerType === 'touch') return
      const bounds = view.getBoundingClientRect()
      x.toggleAttribute('data-near', Math.abs(event.clientY - bounds.bottom) <= 12)
      y.toggleAttribute('data-near', Math.abs(event.clientX - (rtl ? bounds.left : bounds.right)) <= 12)
    }
    view.addEventListener('pointerenter', proximity, { signal })
    view.addEventListener('pointermove', proximity, { signal })
    view.addEventListener('pointerleave', () => {
      x.removeAttribute('data-near')
      y.removeAttribute('data-near')
    }, { signal })
    view.addEventListener('scroll', () => {
      horizontalBar.scroll()
      verticalBar.scroll()
    }, { signal })
    return () => {
      events.abort()
      observer.disconnect()
    }
  }, [])

  return (
    <div
      ref={viewport}
      role={props['aria-label'] || props['aria-labelledby'] ? 'region' : undefined}
      tabIndex={tabIndex ?? (scrollable ? 0 : -1)}
      className={`nkg-scroll ${className}`}
      {...props}
    >
      <div className="nkg-scroll-overlay" aria-hidden="true">
        <div ref={horizontal} className="nkg-scroll-thumb" data-axis="x" hidden />
        <div ref={vertical} className="nkg-scroll-thumb" data-axis="y" hidden />
      </div>
      <div ref={content} className="nkg-scroll-content">{children}</div>
    </div>
  )
}

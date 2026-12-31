import { useRef, useState } from 'react'
import {
  ArrowDown,
  ArrowUp,
  Bold,
  Copy,
  GripHorizontal,
  Maximize2,
  Play,
  Plus,
  Trash2,
  Type,
  X,
} from 'lucide-react'
import { Button, ScrollArea } from '../ui'
import { move, type Deck, type Props, type Shape, type Slide } from './model'
import { box, titleSlide } from './deck'
import { Picture, Tool } from './common'

function Preview({ slide }: { slide: Slide }) {
  return slide.shapes.map((s, i) => (
    <div key={i} className="shape" style={style(s)}>
      {s.image ? <img alt="" src={s.image} /> : s.text}
    </div>
  ))
}
function style(s: Shape) {
  return {
    left: s.x + '%',
    top: s.y + '%',
    width: s.w + '%',
    height: s.h + '%',
    color: s.color,
    background: s.fill,
    fontWeight: s.bold ? 700 : 400,
    fontSize: s.size / 5.4 + 'cqh',
  }
}
export default function Slides({ value, change, report }: Props<Deck>) {
  const { slides, ratio } = value
  const [page, setPage] = useState(0),
    [selected, select] = useState(0)
  const n = Math.min(page, slides.length - 1),
    slide = slides[n],
    shape = slide.shapes[selected]
  const dialog = useRef<HTMLDialogElement>(null)
  function go(i: number) {
    setPage(Math.min(slides.length - 1, Math.max(0, i)))
    select(0)
  }
  function replace(slides: Slide[], i = n) {
    change({ ...value, slides })
    setPage(i)
  }
  function update(data: Partial<Slide>) {
    replace(slides.map((s, i) => (i === n ? { ...slide, ...data } : s)))
  }
  function add(s: Shape) {
    select(slide.shapes.length)
    update({ shapes: [...slide.shapes, s] })
  }
  function patch(data: Partial<Shape>) {
    update({ shapes: slide.shapes.map((s, i) => (i === selected ? { ...s, ...data } : s)) })
  }
  function insert(item: Slide) {
    select(0)
    replace([...slides.slice(0, n + 1), item, ...slides.slice(n + 1)], n + 1)
  }
  const drag = useRef<{ x: number; y: number; s: Shape; resize: boolean } | null>(null)
  const size = { aspectRatio: ratio, width: 'min(94cqw, ' + 88 * ratio + 'cqh)' }
  return (
    <>
      <div className="tools">
        <Button onClick={() => insert(titleSlide())}>
          <Plus />
          新幻灯片
        </Button>
        <Tool title="添加文本框" onClick={() => add(box('', 12 + ((slide.shapes.length * 8) % 60)))}>
          <Type />
        </Tool>
        <Picture
          insert={(image) => add({ ...box(), image, x: 25, y: 25, w: 50, h: 50 })}
          report={report}
        />
        <label>
          背景
          <input
            aria-label="背景"
            type="color"
            value={slide.background}
            onChange={(e) => update({ background: e.target.value })}
          />
        </label>
        {shape && (
          <>
            {!shape.image && (
              <>
                <select
                  aria-label="字号"
                  value={shape.size}
                  onChange={(e) => patch({ size: +e.target.value })}
                >
                  {Array.from(new Set([12, 16, 18, 20, 24, 28, 32, 36, 42, 48, 56, 64, 72, shape.size]))
                    .sort((a, b) => a - b)
                    .map((i) => (
                      <option key={i} value={i}>
                        {Math.round(i)} pt
                      </option>
                    ))}
                </select>
                <Tool
                  title="加粗"
                  aria-pressed={!!shape.bold}
                  onClick={() => patch({ bold: !shape.bold })}
                >
                  <Bold />
                </Tool>
                <input
                  aria-label="文字颜色"
                  title="文字颜色"
                  type="color"
                  value={shape.color}
                  onChange={(e) => patch({ color: e.target.value })}
                />
              </>
            )}
            <Tool
              title="删除对象"
              onClick={() => {
                update({ shapes: slide.shapes.filter((_, i) => i !== selected) })
                select(-1)
              }}
            >
              <Trash2 />
            </Tool>
          </>
        )}
        <Button className="push" onClick={() => dialog.current?.showModal()}>
          <Play />
          放映
        </Button>
      </div>
      <div className="split">
        <aside>
          <div className="tools">
            <Tool title="上移" disabled={!n} onClick={() => replace(move(slides, n, n - 1), n - 1)}>
              <ArrowUp />
            </Tool>
            <Tool
              title="下移"
              disabled={n === slides.length - 1}
              onClick={() => replace(move(slides, n, n + 1), n + 1)}
            >
              <ArrowDown />
            </Tool>
            <Tool title="复制幻灯片" onClick={() => insert(slide)}>
              <Copy />
            </Tool>
            <Tool
              title="删除幻灯片"
              disabled={slides.length === 1}
              onClick={() =>
                replace(
                  slides.filter((_, i) => i !== n),
                  Math.max(n - 1, 0),
                )
              }
            >
              <Trash2 />
            </Tool>
          </div>
          <ScrollArea aria-label="幻灯片列表">
            {slides.map((s, i) => (
              <button className="thumb" key={i} aria-pressed={i === n} onClick={() => go(i)}>
                {i + 1}
                <div className="slide" style={{ aspectRatio: ratio, background: s.background }}>
                  <Preview slide={s} />
                </div>
              </button>
            ))}
          </ScrollArea>
        </aside>
        <div className="stage" onPointerDown={() => select(-1)}>
          <div className="slide" style={{ ...size, background: slide.background }}>
            {slide.shapes.map((s, i) => (
              <div
                className="shape"
                key={n + '-' + i}
                style={style(s)}
                data-active={i === selected}
                onPointerDown={(e) => {
                  e.stopPropagation()
                  select(i)
                }}
              >
                {s.image ? (
                  <img draggable={false} src={s.image} alt="幻灯片图片" />
                ) : (
                  <textarea
                    aria-label={'文本框 ' + (i + 1)}
                    value={s.text}
                    placeholder={i === 0 ? '单击添加标题' : '单击添加文本'}
                    onFocus={() => select(i)}
                    onChange={(e) => patch({ text: e.target.value })}
                  />
                )}
                {selected === i &&
                  [false, true].map((resize) => (
                    <button
                      key={String(resize)}
                      className={resize ? 'resize' : 'grip'}
                      title={resize ? '调整大小' : '拖动位置'}
                      aria-label={resize ? '调整大小' : '拖动位置'}
                      onPointerDown={(e) => {
                        e.currentTarget.setPointerCapture(e.pointerId)
                        drag.current = { x: e.clientX, y: e.clientY, s, resize }
                      }}
                      onPointerMove={(e) => {
                        const d = drag.current
                        if (!d || !e.currentTarget.hasPointerCapture(e.pointerId)) return
                        const parent = e.currentTarget.parentElement!.parentElement!
                        const dx = ((e.clientX - d.x) / parent.clientWidth) * 100,
                          dy = ((e.clientY - d.y) / parent.clientHeight) * 100
                        const clamp = (v: number, min = 0, max = 100) => Math.max(min, Math.min(max, v))
                        patch(
                          d.resize
                            ? { w: clamp(d.s.w + dx, 4, 100 - s.x), h: clamp(d.s.h + dy, 4, 100 - s.y) }
                            : { x: clamp(d.s.x + dx, 0, 100 - s.w), y: clamp(d.s.y + dy, 0, 100 - s.h) },
                        )
                      }}
                      onLostPointerCapture={() => (drag.current = null)}
                    >
                      {resize ? <Maximize2 /> : <GripHorizontal />}
                    </button>
                  ))}
              </div>
            ))}
          </div>
        </div>
      </div>
      <dialog
        ref={dialog}
        className="show"
        aria-label="幻灯片放映"
        onKeyDown={(e) => {
          if (e.key === 'ArrowRight' || e.key === ' ') {
            e.preventDefault()
            go(n + 1)
          }
          if (e.key === 'ArrowLeft') go(n - 1)
        }}
      >
        <div
          className="slide"
          onClick={() => go(n + 1)}
          style={{ ...size, background: slide.background }}
        >
          <Preview slide={slide} />
        </div>
        <div className="line">
          <Button onClick={() => go(n - 1)} disabled={!n}>
            上一页
          </Button>
          {n + 1} / {slides.length}
          <Button onClick={() => go(n + 1)} disabled={n === slides.length - 1}>
            下一页
          </Button>
          <Tool title="结束放映" onClick={() => dialog.current?.close()}>
            <X />
          </Tool>
        </div>
      </dialog>
    </>
  )
}

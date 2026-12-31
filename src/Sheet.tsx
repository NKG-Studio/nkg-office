import { useMemo, useRef, useState, useLayoutEffect } from 'react'
import { Bold, PaintBucket, Plus, RemoveFormatting } from 'lucide-react'
import { Button, ScrollArea } from '../ui'
import type { Book, Cell, Props } from './model'
import { calculator, column, position } from './formula'
import { Tool } from './common'

const W = 124,
  H = 30,
  L = 48
function range(offset: number, length: number, max: number) {
  const start = Math.max(1, Math.floor(offset) + 1)
  return Array.from({ length: Math.min(Math.ceil(length) + 1, max - start + 1) }, (_, i) => start + i)
}

export default function Sheet({ value, change, report }: Props<Book>) {
  const [index, setIndex] = useState(0)
  const active = Math.min(index, value.sheets.length - 1)
  const sheet = value.sheets[active],
    { cells } = sheet
  const [pos, setPos] = useState({ x: 1, y: 1 })
  const current = column(pos.x) + pos.y
  const cell = cells[current] ?? { raw: '' }
  const calc = useMemo(() => calculator(cells), [cells])
  const extent = useMemo(
    () =>
      Object.keys(cells).reduce(
        (m, key) => {
          const { x, y } = position(key)
          return { x: Math.max(x, m.x), y: Math.max(y, m.y) }
        },
        { x: 26, y: 200 },
      ),
    [cells],
  )
  const nx = Math.min(16384, Math.max(extent.x, pos.x) + 10),
    ny = Math.min(1048576, Math.max(extent.y, pos.y) + 50)
  const view = useRef<HTMLDivElement>(null),
    bar = useRef<HTMLInputElement>(null)
  const [bounds, setBounds] = useState({ left: 0, top: 0, w: 0, h: 0 })
  useLayoutEffect(() => {
    const el = view.current!
    const update = () =>
      setBounds({ left: el.scrollLeft, top: el.scrollTop, w: el.clientWidth, h: el.clientHeight })
    const observer = new ResizeObserver(update)
    observer.observe(el)
    el.addEventListener('scroll', update)
    update()
    return () => {
      observer.disconnect()
      el.removeEventListener('scroll', update)
    }
  }, [])
  function patch(data: Record<string, Cell>) {
    change({
      ...value,
      sheets: value.sheets.map((item, i) =>
        i === active ? { ...sheet, cells: { ...cells, ...data } } : item,
      ),
    })
  }
  function edit(data: Partial<Cell>) {
    patch({ [current]: { ...cell, ...data } })
  }
  function select(x: number, y: number) {
    x = Math.min(16384, Math.max(x, 1))
    y = Math.min(1048576, Math.max(y, 1))
    setPos({ x, y })
    const el = view.current!
    el.focus({ preventScroll: true })
    const left = (x - 1) * W,
      top = (y - 1) * H
    el.scrollLeft = Math.min(left, Math.max(el.scrollLeft, left + W + L - el.clientWidth))
    el.scrollTop = Math.min(top, Math.max(el.scrollTop, top + 2 * H - el.clientHeight))
  }
  function add() {
    let n = value.sheets.length + 1
    while (value.sheets.some((s) => s.name.toLowerCase() === 'sheet' + n)) n++
    change({ ...value, sheets: [...value.sheets, { name: 'Sheet' + n, cells: {} }] })
    setIndex(value.sheets.length)
    select(1, 1)
  }
  const xs = range(bounds.left / W, bounds.w / W, nx),
    ys = range(bounds.top / H, bounds.h / H, ny)
  return (
    <>
      <div className="tools">
        <Tool title="加粗" aria-pressed={!!cell.bold} onClick={() => edit({ bold: !cell.bold })}>
          <Bold />
        </Tool>
        <label className="paint" title="单元格底色">
          <PaintBucket />
          <input
            type="color"
            value={cell.fill || '#ffdfa8'}
            aria-label="单元格底色"
            onChange={(e) => edit({ fill: e.target.value })}
          />
        </label>
        <Tool title="清除底色和加粗" onClick={() => edit({ bold: false, fill: '' })}>
          <RemoveFormatting />
        </Tool>
        <b className="address">{current}</b>
        <i>ƒx</i>
        <input
          className="grow"
          aria-label="单元格内容或公式"
          placeholder="输入内容或公式，例如 =SUM(A1:A5)"
          ref={bar}
          value={cell.raw}
          onChange={(e) => edit({ raw: e.target.value, cached: undefined })}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return
            if (e.key === 'Enter' || e.key === 'Tab') {
              e.preventDefault()
              select(pos.x + Number(e.key === 'Tab'), pos.y + Number(e.key === 'Enter'))
            }
            if (e.key === 'Escape') view.current?.focus()
          }}
        />
      </div>
      <ScrollArea
        ref={view}
        aria-label="工作表"
        className="grid"
        tabIndex={0}
        onCopy={(e) => {
          e.preventDefault()
          e.clipboardData.setData('text/plain', cell.raw)
        }}
        onPaste={(e) => {
          e.preventDefault()
          try {
            const next: Record<string, Cell> = {}
            e.clipboardData
              .getData('text/plain')
              .replace(/\r/g, '')
              .replace(/\n$/, '')
              .split('\n')
              .forEach((row, y) =>
                row.split('\t').forEach((raw, x) => {
                  const id = column(x + pos.x) + (y + pos.y)
                  position(id)
                  next[id] = { ...cells[id], raw, cached: undefined }
                }),
              )
            patch(next)
          } catch {
            report('粘贴范围超出工作表边界')
          }
        }}
        onKeyDown={(e) => {
          if (e.ctrlKey || e.metaKey || e.altKey) return
          const { x, y } = pos,
            d = e.shiftKey ? -1 : 1
          switch (e.key) {
            case 'ArrowDown':
              select(x, y + 1)
              break
            case 'ArrowUp':
              select(x, y - 1)
              break
            case 'ArrowLeft':
              select(x - 1, y)
              break
            case 'ArrowRight':
              select(x + 1, y)
              break
            case 'Tab':
              select(x + d, y)
              break
            case 'Delete':
            case 'Backspace':
              edit({ raw: '', cached: undefined })
              break
            case 'Enter':
            case 'F2':
              bar.current?.select()
              break
            default:
              if (e.key.length === 1) {
                edit({ raw: e.key, cached: undefined })
                bar.current?.focus()
              } else return
          }
          e.preventDefault()
        }}
      >
        <div className="cells" style={{ width: nx * W + L, height: (ny + 1) * H }}>
          <div className="columns">
            {xs.map((x) => (
              <b key={x} data-selected={x === pos.x} style={{ left: L + (x - 1) * W, width: W }}>
                {column(x)}
              </b>
            ))}
            <b style={{ left: 0, width: L }}>◢</b>
          </div>
          {ys.map((y) => (
            <div key={y} className="row" style={{ top: H * y }}>
              <b data-selected={y === pos.y} style={{ width: L }}>
                {y}
              </b>
              {xs.map((x) => {
                const id = column(x) + y,
                  c = cells[id],
                  v = calc(id)
                return (
                  <span
                    key={x}
                    title={v}
                    data-selected={current === id}
                    onMouseDown={(e) => {
                      e.preventDefault()
                      select(x, y)
                    }}
                    onDoubleClick={() => bar.current?.select()}
                    style={{
                      left: L + (x - 1) * W,
                      width: W,
                      background: c?.fill,
                      fontWeight: c?.bold ? 700 : 400,
                      textAlign: Number.isFinite(Number(v)) ? 'right' : 'left',
                    }}
                  >
                    {v}
                  </span>
                )
              })}
            </div>
          ))}
        </div>
      </ScrollArea>
      <div className="tools">
        <Tool title="新增工作表" onClick={add}>
          <Plus />
        </Tool>
        <ScrollArea aria-label="工作表列表">
          <div className="line">
            {value.sheets.map((item, i) => (
              <Button
                variant="ghost"
                key={item.name}
                aria-pressed={active === i}
                onClick={() => {
                  setIndex(i)
                  select(1, 1)
                }}
              >
                {item.name}
              </Button>
            ))}
          </div>
        </ScrollArea>
      </div>
    </>
  )
}

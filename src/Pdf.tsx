import { useEffect, useRef, useState } from 'react'
import { getDocument, GlobalWorkerOptions, type PDFDocumentProxy, type RenderTask } from 'pdfjs-dist'
import worker from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
import {
  ArrowLeft,
  ArrowRight,
  ChevronLeft,
  ChevronRight,
  Copy,
  FilePlus2,
  RotateCw,
  Scissors,
  Trash2,
  ZoomIn,
  ZoomOut,
} from 'lucide-react'
import { Button, ScrollArea } from '../ui'
import { move, download, type Paper, type Props } from './model'
import { open, blank, save, rotate } from './paper'
import type { Stroke } from './model'
import { PenLine, Eraser } from 'lucide-react'
import { Tool } from './common'
GlobalWorkerOptions.workerSrc = worker

export default function Pdf({ value, change, report }: Props<Paper>) {
  const { pages, files } = value
  const [index, setIndex] = useState(0),
    [zoom, setZoom] = useState(100)
  const n = Math.min(index, pages.length - 1),
    current = pages[n],
    file = files[current.source]
  const [doc, setDoc] = useState<PDFDocumentProxy>()
  const [busy, setBusy] = useState(false)
  const [pen, setPen] = useState(false),
    [color, setColor] = useState('#ed4940')
  const [stroke, setStroke] = useState<Stroke>()
  const [size, setSize] = useState({ w: 1, h: 1 })
  const canvas = useRef<HTMLCanvasElement>(null),
    input = useRef<HTMLInputElement>(null)
  useEffect(() => {
    let active = true
    const root = new URL('./pdf/', document.baseURI).href
    const loader = getDocument({
      data: file.slice(0),
      cMapUrl: root + 'cmaps/',
      standardFontDataUrl: root + 'standard_fonts/',
      wasmUrl: root + 'wasm/',
      iccUrl: root + 'iccs/',
    })
    loader.promise
      .then((d) => {
        if (active) setDoc(d)
      })
      .catch((err) => {
        if (active) report(err)
      })
    return () => {
      active = false
      setDoc(undefined)
      void loader.destroy()
    }
  }, [file, report])
  useEffect(() => {
    if (!doc) return
    const el = canvas.current!
    let active = true,
      task: RenderTask | undefined
    el.style.visibility = 'hidden'
    doc
      .getPage(current.index + 1)
      .then((p) => {
        if (!active) return
        const rotation = p.rotate + current.rotation
        const base = p.getViewport({ scale: 1, rotation })
        const scale = Math.min(zoom / 75, 8000 / Math.max(base.width, base.height))
        const density = Math.min(
          devicePixelRatio,
          2,
          Math.sqrt(16000000 / base.width / base.height) / scale,
        )
        const viewport = p.getViewport({ scale: scale * density, rotation })
        el.width = viewport.width
        el.height = viewport.height
        el.style.width = base.width * scale + 'px'
        setSize({ w: base.width, h: base.height })
        task = p.render({ canvas: el, viewport })
        return task.promise
      })
      .then(() => {
        if (active) el.style.visibility = 'visible'
      })
      .catch((err) => {
        if (active) report(err)
      })
    return () => {
      active = false
      task?.cancel()
    }
  }, [doc, current.index, current.rotation, zoom, report, n])
  function apply(pages: Paper['pages'], i: number) {
    change({ files, pages })
    setIndex(i)
  }
  async function append(f?: File) {
    setBusy(true)
    try {
      const other = f ? await open(await f.arrayBuffer()) : await blank()
      change({
        files: [...files, ...other.files],
        pages: [...pages, ...other.pages.map((p) => ({ ...p, source: files.length }))],
      })
      setIndex(pages.length)
    } catch (e) {
      report(e)
    } finally {
      setBusy(false)
    }
  }
  return (
    <>
      <div className="tools">
        <Tool title="上一页" disabled={!n} onClick={() => setIndex(n - 1)}>
          <ChevronLeft />
        </Tool>
        <select aria-label="跳转页面" value={n} onChange={(e) => setIndex(+e.target.value)}>
          {pages.map((_, i) => (
            <option key={i} value={i}>
              {i + 1} / {pages.length}
            </option>
          ))}
        </select>
        <Tool title="下一页" disabled={n === pages.length - 1} onClick={() => setIndex(n + 1)}>
          <ChevronRight />
        </Tool>
        <Tool title="缩小" disabled={zoom <= 25} onClick={() => setZoom(zoom - 25)}>
          <ZoomOut />
        </Tool>
        {zoom}%
        <Tool title="放大" disabled={zoom >= 300} onClick={() => setZoom(zoom + 25)}>
          <ZoomIn />
        </Tool>
        <Tool
          title="顺时针旋转"
          onClick={() =>
            apply(
              pages.map((p, i) => (i === n ? { ...p, rotation: (p.rotation + 90) % 360 } : p)),
              n,
            )
          }
        >
          <RotateCw />
        </Tool>
        <Tool title="手写批注" aria-pressed={pen} onClick={() => setPen(!pen)}>
          <PenLine />
        </Tool>
        {pen && (
          <input
            type="color"
            aria-label="画笔颜色"
            value={color}
            onChange={(e) => setColor(e.target.value)}
          />
        )}
        <Tool
          title="清除本页手写批注"
          disabled={!current.ink?.length}
          onClick={() =>
            apply(
              pages.map((p, i) => (i === n ? { ...p, ink: [] } : p)),
              n,
            )
          }
        >
          <Eraser />
        </Tool>
        <Tool title="前移页面" disabled={!n} onClick={() => apply(move(pages, n, n - 1), n - 1)}>
          <ArrowLeft />
        </Tool>
        <Tool
          title="后移页面"
          disabled={n === pages.length - 1}
          onClick={() => apply(move(pages, n, n + 1), n + 1)}
        >
          <ArrowRight />
        </Tool>
        <Tool
          title="复制页面"
          onClick={() => apply([...pages.slice(0, n), current, ...pages.slice(n)], n + 1)}
        >
          <Copy />
        </Tool>
        <Tool
          title="删除页面"
          disabled={pages.length === 1}
          onClick={() =>
            apply(
              pages.filter((_, i) => i !== n),
              Math.max(0, n - 1),
            )
          }
        >
          <Trash2 />
        </Tool>
        <Tool title="追加空白页" disabled={busy} onClick={() => append()}>
          <FilePlus2 />
        </Tool>
        <Button onClick={() => input.current?.click()} disabled={busy}>
          合并 PDF
        </Button>
        <input
          hidden
          type="file"
          ref={input}
          accept=".pdf"
          onChange={(e) => {
            const f = e.target.files?.[0]
            e.target.value = ''
            if (f) void append(f)
          }}
        />
        <Button
          onClick={() =>
            save({ files, pages: [current] })
              .then((blob) => download('第' + (n + 1) + '页.pdf', blob))
              .catch(report)
          }
        >
          <Scissors />
          提取当前页
        </Button>
      </div>
      <ScrollArea key={n} aria-label="PDF 页面" className="paper">
        <div className="pdf-page">
          <canvas ref={canvas} aria-label={'第 ' + (n + 1) + ' 页'} />
          <svg
            viewBox={'0 0 ' + size.w + ' ' + size.h}
            style={{ pointerEvents: pen ? 'auto' : 'none' }}
            onPointerDown={(e) => {
              if (!e.isPrimary || e.button !== 0) return
              e.currentTarget.setPointerCapture(e.pointerId)
              setStroke({ color, points: [point(e)] })
            }}
            onPointerMove={(e) => {
              if (!e.currentTarget.hasPointerCapture(e.pointerId)) return
              const next = point(e)
              setStroke((s) => s && { ...s, points: [...s.points, next] })
            }}
            onPointerUp={(e) => {
              if (!stroke || !e.currentTarget.hasPointerCapture(e.pointerId)) return
              const line = { ...stroke, points: [...stroke.points, point(e)] }
              apply(
                pages.map((p, i) => (i === n ? { ...p, ink: [...(p.ink ?? []), line] } : p)),
                n,
              )
              setStroke(undefined)
            }}
            onLostPointerCapture={() => setStroke(undefined)}
          >
            {[...(current.ink ?? []), ...(stroke ? [stroke] : [])].map((line, i) => (
              <polyline
                key={i}
                points={line.points
                  .map((p) => {
                    const { x, y } = rotate(p, current.rotation)
                    return x * size.w + ',' + y * size.h
                  })
                  .join(' ')}
                stroke={line.color}
                fill="none"
                strokeWidth={Math.min(size.w, size.h) / 300}
                strokeLinejoin="round"
                strokeLinecap="round"
              />
            ))}
          </svg>
        </div>
      </ScrollArea>
    </>
  )
  function point(e: React.PointerEvent<SVGSVGElement>) {
    const rect = e.currentTarget.getBoundingClientRect()
    const clamp = (n: number) => Math.max(0, Math.min(1, n))
    return rotate(
      { x: clamp((e.clientX - rect.left) / rect.width), y: clamp((e.clientY - rect.top) / rect.height) },
      -current.rotation,
    )
  }
}

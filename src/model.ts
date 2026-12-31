import type { JSONContent } from '@tiptap/react'

export type Cell = { raw: string; bold?: boolean; fill?: string; cached?: string }
export type Book = { sheets: { name: string; cells: Record<string, Cell> }[]; original?: ArrayBuffer }
export type Shape = {
  x: number
  y: number
  w: number
  h: number
  text: string
  size: number
  color: string
  bold?: boolean
  image?: string
  fill?: string
}
export type Slide = { background: string; shapes: Shape[] }
export type Deck = { slides: Slide[]; ratio: number }
export type Point = { x: number; y: number }
export type Stroke = { points: Point[]; color: string }
export type Page = { source: number; index: number; rotation: number; ink?: Stroke[] }
export type Paper = { files: ArrayBuffer[]; pages: Page[] }
export type Types = { xlsx: Book; pptx: Deck; pdf: Paper; docx: JSONContent }
export type Kind = keyof Types
export type Props<T> = { value: T; change: (next: T) => void; report: (error: unknown) => void }

export function move<T>(items: T[], from: number, to: number) {
  const copy = items.slice()
  copy.splice(to, 0, ...copy.splice(from, 1))
  return copy
}
export function readImage(file: File) {
  return new Promise<string>((resolve, reject) => {
    if (!['image/png', 'image/jpeg'].includes(file.type)) return reject(Error('请选择 PNG 或 JPEG 图片'))
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })
}
export function download(name: string, blob: Blob) {
  const link = document.createElement('a')
  link.href = URL.createObjectURL(blob)
  link.download = name
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 60000)
}

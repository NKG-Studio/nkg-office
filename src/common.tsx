import { Button } from '../ui'
import { ImagePlus } from 'lucide-react'
import { readImage } from './model'
import { useRef, type ComponentProps } from 'react'
export function Tool({ title, ...props }: ComponentProps<typeof Button> & { title: string }) {
  return <Button variant="ghost" title={title} aria-label={title} {...props} />
}
export function Picture({
  insert,
  report,
}: {
  insert: (url: string) => void
  report: (error: unknown) => void
}) {
  const ref = useRef<HTMLInputElement>(null)
  return (
    <>
      <Tool title="插入图片" onClick={() => ref.current?.click()}>
        <ImagePlus />
      </Tool>
      <input
        ref={ref}
        type="file"
        hidden
        accept="image/jpeg,image/png"
        onChange={(e) => {
          const file = e.target.files?.[0]
          e.target.value = ''
          if (file) readImage(file).then(insert).catch(report)
        }}
      />
    </>
  )
}

import { useEffect } from 'react'
import { EditorContent, useEditor, type JSONContent } from '@tiptap/react'
import {
  Bold,
  Italic,
  Underline,
  Strikethrough,
  List,
  ListOrdered,
  AlignLeft,
  AlignCenter,
  AlignRight,
  RemoveFormatting,
} from 'lucide-react'
import { ScrollArea } from '../ui'
import { Picture, Tool } from './common'
import { extensions, cleanHTML } from './document'
import type { Props } from './model'

export default function Word({ value, change, report }: Props<JSONContent>) {
  const editor = useEditor({
    immediatelyRender: false,
    extensions,
    content: value,
    shouldRerenderOnTransaction: true,
    editorProps: {
      attributes: { 'aria-label': '文档正文' },
      transformPastedHTML: cleanHTML,
      handleDrop: (_, e) => !!e.dataTransfer?.files.length,
    },
    onUpdate: ({ editor }) => change(editor.getJSON()),
  })
  useEffect(() => {
    if (editor && !editor.isDestroyed && JSON.stringify(value) !== JSON.stringify(editor.getJSON()))
      editor.commands.setContent(value, { emitUpdate: false })
  }, [editor, value])
  if (!editor) return null
  const chain = () => editor.chain().focus()
  return (
    <>
      <div
        className="tools"
        onMouseDown={(e) => {
          if ((e.target as Element).closest('button')) e.preventDefault()
        }}
      >
        <select
          aria-label="段落样式"
          value={editor.getAttributes('heading').level ?? 0}
          onChange={(e) => {
            const level = +e.target.value as 1 | 2 | 3
            if (level) chain().setHeading({ level }).run()
            else chain().setParagraph().run()
          }}
        >
          <option value="0">正文</option>
          {[1, 2, 3, 4, 5, 6].map((i) => (
            <option key={i} value={i}>
              标题 {i}
            </option>
          ))}
        </select>
        {(
          [
            ['bold', '加粗', Bold],
            ['italic', '倾斜', Italic],
            ['underline', '下划线', Underline],
            ['strike', '删除线', Strikethrough],
          ] as const
        ).map(([name, title, Icon]) => (
          <Tool
            key={name}
            title={title}
            aria-pressed={editor.isActive(name)}
            onClick={() => chain().toggleMark(name).run()}
          >
            <Icon />
          </Tool>
        ))}
        <span className="divider" />
        {(
          [
            ['left', '左对齐', AlignLeft],
            ['center', '居中', AlignCenter],
            ['right', '右对齐', AlignRight],
          ] as const
        ).map(([align, title, Icon]) => (
          <Tool
            key={align}
            title={title}
            aria-pressed={editor.isActive({ textAlign: align })}
            onClick={() => chain().setTextAlign(align).run()}
          >
            <Icon />
          </Tool>
        ))}
        <span className="divider" />
        <Tool
          title="项目符号"
          aria-pressed={editor.isActive('bulletList')}
          onClick={() => chain().toggleBulletList().run()}
        >
          <List />
        </Tool>
        <Tool
          title="编号"
          aria-pressed={editor.isActive('orderedList')}
          onClick={() => chain().toggleOrderedList().run()}
        >
          <ListOrdered />
        </Tool>
        <Picture insert={(src) => chain().setImage({ src }).run()} report={report} />
        <Tool title="清除格式" onClick={() => chain().clearNodes().unsetAllMarks().run()}>
          <RemoveFormatting />
        </Tool>
      </div>
      <ScrollArea aria-label="Word 编辑区" className="paper word">
        <EditorContent editor={editor} />
      </ScrollArea>
    </>
  )
}

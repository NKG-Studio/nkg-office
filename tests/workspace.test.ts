// @vitest-environment jsdom
import 'fake-indexeddb/auto'
import { expect, it, vi } from 'vitest'

it('新建工作簿，编辑、撤销、重做并持久化草稿', async () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  )
  document.body.innerHTML = '<div id="root"></div>'
  await import('../src/main')
  const find = <T extends HTMLElement = HTMLElement>(selector: string) =>
    document.querySelector<T>(selector)!
  async function wait(selector: string) {
    await vi.waitFor(() => expect(find(selector)).toBeTruthy(), { timeout: 5000 })
    return find(selector)
  }
  ;(await wait('.card.xlsx button')).click()
  const table = await wait('[aria-label="工作表"]')
  const bar = find<HTMLInputElement>('[aria-label="单元格内容或公式"]')
  table.dispatchEvent(new KeyboardEvent('keydown', { key: '8', bubbles: true }))
  await vi.waitFor(() => expect(bar.value).toBe('8'))
  find('[title="撤销 Ctrl+Z"]').click()
  await vi.waitFor(() => expect(bar.value).toBe(''))
  find('[title="重做 Ctrl+Y"]').click()
  await vi.waitFor(() => expect(bar.value).toBe('8'))
  find('[title*="保存到此浏览器"]').click()
  await vi.waitFor(() => expect(document.body.textContent).toContain('已保存'))
  find('[title="返回工作台"]').click()
  await wait('.recent .xlsx')
  ;(await wait('.card.pptx button')).click()
  await wait('textarea')
  find('[title="返回工作台"]').click()
  ;(await wait('.card.docx button')).click()
  await wait('.tiptap')
  find('[title="返回工作台"]').click()
  ;(await wait('.recent .xlsx')).click()
  await wait('[aria-label="工作表"]')
  expect(find<HTMLInputElement>('[aria-label="单元格内容或公式"]').value).toBe('8')
}, 20000)

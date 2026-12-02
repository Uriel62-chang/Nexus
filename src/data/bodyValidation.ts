const blockTypes = new Set(['paragraph', 'heading', 'bulletListItem', 'numberedListItem', 'checkListItem', 'toggleListItem', 'quote', 'codeBlock', 'divider', 'table', 'image', 'file', 'audio', 'video', 'formula'])

export function validateInline(value: unknown): void {
  if (typeof value === 'string') return
  if (!Array.isArray(value)) throw Error('正文行内内容无效')
  for (const item of value) {
    if (typeof item === 'string') continue
    if (!item || typeof item !== 'object' || Array.isArray(item)) throw Error('正文行内内容无效')
    const x = item as Record<string, unknown>
    if (x.type === 'text') {
      if (typeof x.text !== 'string' || (x.styles !== undefined && (!x.styles || typeof x.styles !== 'object' || Array.isArray(x.styles)))) throw Error('正文文字格式无效')
    } else if (x.type === 'link') {
      if (typeof x.href !== 'string') throw Error('链接格式无效')
      validateInline(x.content)
    } else if (x.type === 'inlineMath') {
      if (!x.props || typeof x.props !== 'object' || typeof (x.props as Record<string, unknown>).latex !== 'string') throw Error('行内公式格式无效')
    } else if (x.type !== 'docRef') throw Error('正文行内类型无效')
  }
}

export function validateBlocks(blocks: unknown[], depth = 0): void {
  if (depth > 100) throw Error('正文嵌套过深')
  for (const item of blocks) {
    if (!item || typeof item !== 'object' || Array.isArray(item)) throw Error('正文块格式无效')
    const block = item as Record<string, unknown>
    if (typeof block.type !== 'string' || !blockTypes.has(block.type)) throw Error('正文块类型无效')
    if (block.id !== undefined && (typeof block.id !== 'string' || !block.id)) throw Error('正文块 ID 无效')
    if (block.props !== undefined && (!block.props || typeof block.props !== 'object' || Array.isArray(block.props))) throw Error('正文块属性无效')
    if (block.type === 'table') {
      const table = block.content as Record<string, unknown> | undefined
      if (!table || typeof table !== 'object' || table.type !== 'tableContent' || !Array.isArray(table.rows) || !table.rows.length) throw Error('表格格式无效')
      for (const row of table.rows) {
        if (!row || typeof row !== 'object' || !Array.isArray(row.cells) || !row.cells.length) throw Error('表格行无效')
        for (const cell of row.cells) {
          if (cell && typeof cell === 'object' && !Array.isArray(cell) && cell.type === 'tableCell') validateInline(cell.content ?? [])
          else validateInline(cell)
        }
      }
    } else if (['paragraph', 'heading', 'bulletListItem', 'numberedListItem', 'checkListItem', 'toggleListItem', 'quote', 'codeBlock'].includes(block.type) && block.content !== undefined) validateInline(block.content)
    if (block.children !== undefined) {
      if (!Array.isArray(block.children)) throw Error('正文子块无效')
      validateBlocks(block.children, depth + 1)
    }
  }
}

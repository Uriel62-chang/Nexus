import type { Doc } from './db'

export interface RelationRepair {
  documents: Doc[]
  repairs: string[]
}

// Old versions kept the previous parent marker after an active node was moved,
// or left active children under a deleted parent. Those rows are invisible in
// the tree, so normalize them before validation and on startup.
export function repairDocumentRelations(documents: Doc[]): RelationRepair {
  const byId = new Map(documents.map(doc => [doc.id, doc]))
  const repairs: string[] = []
  const repaired = documents.map(original => {
    if (original.deletedAt) return original
    let doc = original
    const title = typeof doc.title === 'string' && doc.title ? doc.title : '未命名'
    if (doc.orphanedParentId != null) {
      repairs.push(`已清除活跃文档“${title}”的旧父节点标记`)
      doc = { ...doc, orphanedParentId: null }
    }
    if (doc.parentId) {
      const parent = byId.get(doc.parentId)
      if (!parent) {
        repairs.push(`已将“${title}”提升到顶层：父节点不存在`)
        doc = { ...doc, parentId: null, orphanedParentId: null }
      } else if (parent.deletedAt) {
        repairs.push(`已将“${title}”提升到顶层：父节点已在回收站`)
        doc = { ...doc, parentId: null, orphanedParentId: null }
      }
    }
    return doc
  })
  return { documents: repaired, repairs }
}

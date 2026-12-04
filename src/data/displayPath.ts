/** Render Windows extended paths for people without altering the filesystem path. */
export function displayPath(path:string):string {
 if (/^\\\\\?\\UNC\\/i.test(path)) return '\\\\'+path.slice(8)
 if (/^\\\\\?\\[a-z]:\\/i.test(path)) return path.slice(4)
 return path
}

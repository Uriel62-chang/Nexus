import { describe, expect, it } from 'vitest'
import { displayPath } from '../src/data/displayPath'
describe('displayPath',()=>{
 it('renders Windows drive and UNC paths without their extended prefix',()=>{
  expect(displayPath(String.raw`\\?\C:\Users\user\Desktop\导出`)).toBe(String.raw`C:\Users\user\Desktop\导出`)
  expect(displayPath(String.raw`\\?\UNC\server\share\folder`)).toBe(String.raw`\\server\share\folder`)
 })
 it('leaves ordinary and device paths unchanged',()=>{
  expect(displayPath(String.raw`D:\Nexus\data`)).toBe(String.raw`D:\Nexus\data`)
  expect(displayPath(String.raw`\\?\Volume{abc}\data`)).toBe(String.raw`\\?\Volume{abc}\data`)
 })
})

import { defineConfig } from '@playwright/test'
export default defineConfig({timeout:120000,testDir:'./tests',testMatch:'ui-shell.spec.ts',use:{baseURL:'http://127.0.0.1:5174'},webServer:{command:'npx vite --mode ui-shell --port 5174',url:'http://127.0.0.1:5174',reuseExistingServer:false}})

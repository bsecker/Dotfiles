-- Options are automatically loaded before lazy.nvim startup
-- Default options that are always set: https://github.com/LazyVim/LazyVim/blob/main/lua/lazyvim/config/options.lua
-- Add any additional options here

-- Keep explicit formatting available, but never format as part of a write/autosave.
vim.g.autoformat = false

-- vim.g.lazyvim_python_lsp = "pyright"
vim.g.lazyvim_python_lsp = "ty"

vim.opt.wrap = true
vim.opt.wildignore:append({ "*/applications/PX4-Autopilot/*" })

-- let repos define their own nvim config
vim.o.exrc = true

-- Use the nearest Git root; fall back to Neovim's working directory
-- I added this because I want Space Space search to always look through the repo
vim.g.root_spec = { ".git", "cwd" }

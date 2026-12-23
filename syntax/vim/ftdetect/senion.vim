" Detect Senion source files.
" Install with: sen syntax install

augroup senion_filetype
  autocmd!
  autocmd BufNewFile,BufRead *.sen setfiletype senion
augroup END

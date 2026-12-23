" Vim syntax file for Senion.
" Install with: sen syntax install
" Or copy to ~/.vim/syntax/senion.vim (Vim and Neovim read ~/.vim).

if exists("b:current_syntax")
  finish
endif

syntax keyword senionKeyword fn shape when elsewhen otherwise then end while do for in match case return break continue use export as
syntax keyword senionBoolean true false nil
syntax keyword senionOperator and or not

syntax keyword senionNamespace math fs path time rand proc os text lists dicts maps json csv regex crypto bin fetch ws tasks http web url log color ansi semver fmt stats
syntax keyword senionBuiltin echo print show inspect type_of typeof str int float bool bytes len range args env cwd exit assert panic attempt input sleep test now_ms split lines words join trim strip trim_start trim_end upper lower capitalize title replace starts_with ends_with contains index_of last_index_of slice chars repeat pad_left pad_right ord chr format map filter reduce reject flat_map flatten find find_index any all count sum min max first last sort sort_by reverse take drop take_while drop_while zip enumerate unique group_by chunk partition push pop shift unshift keys values items get set has delete merge pick omit

syntax match senionNumber "\<[0-9][0-9_]*\(\.[0-9][0-9_]*\)\?\([eE][+-]\?[0-9]\+\)\?"
syntax match senionFunction "\<fn\s\+\zs[A-Za-z_][A-Za-z0-9_]*"
syntax match senionType "\<shape\s\+\zs[A-Z][A-Za-z0-9_]*"
syntax match senionField "\.[A-Za-z_][A-Za-z0-9_]*"
syntax match senionSymbol "[-+*/%<>=!&|^~?]\+"

syntax region senionString start=+"+ skip=+\\.+ end=+"+
syntax region senionRawString start=+'+ skip=+\\.+ end=+'+
syntax region senionTripleString start=+"""+ end=+"""+
syntax region senionTripleRawString start=+'''+ end=+'''+

" Comments last so they cover keywords and punctuation to the end of the line.
syntax match senionComment "#.*$"

highlight default link senionKeyword Keyword
highlight default link senionBoolean Boolean
highlight default link senionOperator Operator
highlight default link senionSymbol Operator
highlight default link senionNamespace Type
highlight default link senionBuiltin Function
highlight default link senionFunction Function
highlight default link senionType Type
highlight default link senionField Identifier
highlight default link senionNumber Number
highlight default link senionString String
highlight default link senionRawString String
highlight default link senionTripleString String
highlight default link senionTripleRawString String
highlight default link senionComment Comment

let b:current_syntax = "senion"

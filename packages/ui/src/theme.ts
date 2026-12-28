// 自托管 MiSans（中文 + 西文），按 unicode-range 分片，浏览器只下用到的字形。
// 后声明的优先：界面文字用打包时生成的小字体（vite-config 里的 ui-font），其余的字用前面的
import 'misans/lib/Normal/MiSansVF.min.css'
import './fonts.css'
import 'virtual:ui-font.css'
import './style.css'

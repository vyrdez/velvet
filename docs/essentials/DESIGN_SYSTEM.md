# Design System & Motion Specification - Velvet

## 1. Visual Philosophy
Velvet uses an OLED-first dark cinema aesthetic for both desktop monitors and 4K OLED televisions (Sony BRAVIA XR-55A80J):
- **True OLED Dark Canvas**: Deep near-black canvas (`#08080b`) so posters, backdrops, and HDR video pop without gray haze.
- **Layered Frosted Glass**: Floating navigation pills, detail modals, and chips use translucent surfaces with saturated backdrop blur and subtle top specular hairlines.
- **Content First**: Full-bleed hero artwork with multi-stop vignettes and generous 2:3 poster rails.

## 2. Color Tokens
| Token | Value | Usage |
|---|---|---|
| `--color-canvas` | `#08080b` | App root background (OLED dark) |
| `--color-surface` | `#101015` | Secondary cards & containers |
| `--color-elevated` | `#15151b` | Poster placeholders & elevated tiles |
| `--color-fg` | `#f6f5f3` | Primary warm-white typography |
| `--color-muted` | `#aaa8b2` | Secondary copy, metadata, inactive nav |
| `--color-faint` | `#74727d` | Captions, file sizes, subtle hints |
| `--color-accent` | `#3d9bff` | Brand dot, active filters, 4K badges, focus ring |
| `--color-star` | `#ffc857` | TMDB rating star & score |
| Positive / Live | `#34d399` | MPV Ready badge, active peers, Saved check |

## 3. Typography
- **Display / Headings**: `"Bricolage Grotesque", "Manrope", system-ui, sans-serif` (weights 600–800, tight tracking).
- **Body / UI**: `"Manrope", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif` (weights 400–700).

## 4. Glass & Motion Tokens
- **`.glass-chip`**: `rgba(255,255,255,0.07)` + `blur(12px) saturate(160%)` + `1px solid rgba(255,255,255,0.09)` + `inset 0 1px 0 rgba(255,255,255,0.12)`.
- **`.glass`**: `rgba(20,20,27,0.72)` + `blur(22px) saturate(175%)`.
- **`.glass-strong`**: `rgba(14,14,20,0.88)` + `blur(32px) saturate(185%)` + deep drop shadow.
- **Easing**: `--ease-glass: cubic-bezier(0.25, 1, 0.5, 1)` (`180ms–300ms`).
- **Focus / D-Pad**: `2px solid #3d9bff` ring with subtle `1.035x` card lift.

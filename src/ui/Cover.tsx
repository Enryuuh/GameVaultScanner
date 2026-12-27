import { useState } from 'react'
import { File, Folder } from 'lucide-react'
import { api } from '../lib/api'
import type { DetectedGame } from '../lib/types'

/** Portada local del juego, o su inicial si no hay. */
export default function Cover({ item, className = '' }: { item: DetectedGame; className?: string }) {
  const [failed, setFailed] = useState(false)
  const box = `shrink-0 rounded-md bg-fill ${className}`

  if (item.cover && !failed) {
    // Solo Steam tiene portadas verticales. Lo demas son logos cuadrados, que recortados no se reconocen.
    const vertical = item.platform === 'steam'
    const image = (
      <img
        src={api.imageUrl(item.cover)}
        alt=""
        loading="lazy"
        decoding="async"
        draggable={false}
        onError={() => setFailed(true)}
        className={vertical ? `${box} object-cover` : `aspect-square w-full rounded-md object-contain ${item.cover.endsWith('.ico') ? '' : 'bg-logo'}`}
      />
    )
    return vertical ? image : <span className={`grid shrink-0 place-items-center ${className}`}>{image}</span>
  }
  return (
    <span className={`${box} grid place-items-center font-semibold text-soft`} aria-hidden="true">
      {item.kind === 'folder' ? <Folder size={18} /> : item.kind === 'file' ? <File size={18} /> : item.name.charAt(0).toUpperCase()}
    </span>
  )
}

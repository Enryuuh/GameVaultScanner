import { useState } from 'react'
import { File, Folder } from 'lucide-react'
import { api } from '../lib/api'
import type { DetectedGame } from '../lib/types'

/** Portada local del juego, o su inicial si no hay. */
export default function Cover({ item, className = '' }: { item: DetectedGame; className?: string }) {
  const [failed, setFailed] = useState(false)
  const box = `shrink-0 rounded-md bg-sunken ${className}`

  if (item.cover && !failed) {
    return (
      <img
        src={api.imageUrl(item.cover)}
        alt=""
        loading="lazy"
        decoding="async"
        draggable={false}
        onError={() => setFailed(true)}
        className={`${box} object-cover`}
      />
    )
  }
  return (
    <span className={`${box} grid place-items-center font-semibold text-soft`} aria-hidden="true">
      {item.kind === 'folder' ? <Folder size={18} /> : item.kind === 'file' ? <File size={18} /> : item.name.charAt(0).toUpperCase()}
    </span>
  )
}

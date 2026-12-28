import { useState } from 'react';
import type React from 'react';

export function useLiteColDrag(
  onReorder: (fromId: string, toId: string) => void,
  locked = false
) {
  const [dragColId, setDragColId] = useState<string | null>(null);
  const [overColId, setOverColId] = useState<string | null>(null);

  const getHeaderDragProps = (colId: string) => {
    if (locked) return {};
    return {
      draggable: true,
      onDragStart: (e: React.DragEvent) => {
        setDragColId(colId);
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', colId);
      },
      onDragOver: (e: React.DragEvent) => {
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        if (overColId !== colId) setOverColId(colId);
      },
      onDragLeave: () => {
        if (overColId === colId) setOverColId(null);
      },
      onDrop: (e: React.DragEvent) => {
        e.preventDefault();
        const fromId = dragColId || e.dataTransfer.getData('text/plain');
        if (fromId && fromId !== colId) {
          onReorder(fromId, colId);
        }
        setDragColId(null);
        setOverColId(null);
      },
      onDragEnd: () => {
        setDragColId(null);
        setOverColId(null);
      },
    };
  };

  return { dragColId, overColId, getHeaderDragProps };
}

import React from 'react';
import type { CapsuleStyle, GridMode } from '../../types/argus';

interface UiSurfaceProps {
  as?: 'div' | 'aside' | 'header' | 'footer' | 'main' | 'section';
  className?: string;
  id?: string;
  gridMode?: GridMode;
  capsuleStyle?: CapsuleStyle | 'off';
  editable?: boolean;
  style?: React.CSSProperties;
  onDragOver?: React.DragEventHandler<HTMLElement>;
  onDragLeave?: React.DragEventHandler<HTMLElement>;
  onDrop?: React.DragEventHandler<HTMLElement>;
  children: React.ReactNode;
}

export const UiSurface: React.FC<UiSurfaceProps> = ({
  as: Tag = 'div',
  className = '',
  id,
  gridMode,
  capsuleStyle,
  editable,
  style,
  onDragOver,
  onDragLeave,
  onDrop,
  children,
}) => {
  const gridCls =
    gridMode === 'none'
      ? 'z-grid-none'
      : gridMode === 'full'
        ? 'z-grid-full'
        : gridMode === 'rows_only'
          ? 'z-grid-rows'
          : '';
  const capCls =
    capsuleStyle && capsuleStyle !== 'off' ? `z-cap-${capsuleStyle}` : '';
  const classes = [className, gridCls, capCls, editable ? 'editable-zone' : '']
    .filter(Boolean)
    .join(' ');
  return (
    <Tag
      id={id}
      className={classes}
      style={style}
      onDragOver={onDragOver}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
    >
      {children}
    </Tag>
  );
};

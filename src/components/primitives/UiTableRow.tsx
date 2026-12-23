import React from 'react';

interface UiTableRowProps {
  selected?: boolean;
  progress?: number;
  showProgressUnderline?: boolean;
  active?: boolean;
  onClick?: () => void;
  children: React.ReactNode;
}

export const UiTableRow: React.FC<UiTableRowProps> = ({
  selected = false,
  progress = 0,
  showProgressUnderline = false,
  active = false,
  onClick,
  children,
}) => (
  <tr
    className={[selected ? 'selected' : '', active ? 'is-active-row' : ''].filter(Boolean).join(' ')}
    onClick={onClick}
  >
    {children}
    {showProgressUnderline && progress > 0 && progress < 100 && (
      <td
        style={{
          position: 'absolute',
          left: 0,
          right: 0,
          bottom: 0,
          height: 2,
          padding: 0,
          pointerEvents: 'none',
          border: 'none',
        }}
      >
        <div className="row-prog">
          <div className={`row-prog-in${active ? ' active' : ''}`} style={{ width: `${progress}%` }} />
        </div>
      </td>
    )}
  </tr>
);

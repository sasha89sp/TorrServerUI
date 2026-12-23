import React from 'react';
import { ArgusIcon } from '../ArgusIcon';

interface UiSettingsRowProps {
  icon: string;
  title: string;
  subtitle?: string;
  statusNode: React.ReactNode;
  controlNode: React.ReactNode;
  wide?: boolean;
}

export const UiSettingsRow: React.FC<UiSettingsRowProps> = ({
  icon,
  title,
  subtitle,
  statusNode,
  controlNode,
  wide,
}) => (
  <div className={wide ? 'set-row set-row-wide' : 'set-row'}>
    <div className="set-col-1">
      <div className="set-ico-box">
        <ArgusIcon name={icon} size={15} />
      </div>
      <div className="set-text">
        <div className="set-title">{title}</div>
        {subtitle && <div className="set-sub">{subtitle}</div>}
      </div>
    </div>
    <div className="set-col-2">
      <div className="cap-status">{statusNode}</div>
    </div>
    <div className="set-col-3">{controlNode}</div>
  </div>
);

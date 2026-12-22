import React from 'react';
import { cn } from '@/lib/utils';

interface GrisLogoProps {
  size?: number;
  className?: string;
}

/**
 * User's custom Grid Shaper 5x5 brand mark (shaper.ui8.dev).
 */
export const GrisLogo: React.FC<GrisLogoProps> = ({ size = 20, className }) => (
  <svg
    width={size}
    height={size}
    viewBox="-35 -35 570 570"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    className={cn('shrink-0 rounded-[4px]', className)}
    aria-hidden="true"
  >
    <rect x="-35" y="-35" width="570" height="570" rx="96" fill="#ebe6dc" />
    <path
      d="M300 50A50 50 0 0 0 350 100A50 50 0 0 1 400 150A50 50 0 0 0 450 200A50 50 0 0 1 500 250L500 350A50 50 0 0 1 450 400A50 50 0 0 0 400 450A50 50 0 0 1 350 500L250 500A50 50 0 0 1 200 450A50 50 0 0 0 150 400A50 50 0 0 1 100 350A50 50 0 0 0 50 300A50 50 0 0 1 0 250L0 150A50 50 0 0 1 50 100A50 50 0 0 0 100 50A50 50 0 0 1 150 0L250 0A50 50 0 0 1 300 50ZM100 150L100 250A50 50 0 0 0 150 300A50 50 0 0 0 200 250A50 50 0 0 1 250 200A50 50 0 0 0 300 150A50 50 0 0 0 250 100L150 100A50 50 0 0 0 100 150ZM300 250A50 50 0 0 1 250 300A50 50 0 0 0 200 350A50 50 0 0 0 250 400L350 400A50 50 0 0 0 400 350L400 250A50 50 0 0 0 350 200A50 50 0 0 0 300 250Z"
      fill="#1d1c1a"
    />
  </svg>
);

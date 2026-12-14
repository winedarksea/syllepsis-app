import { equalEarthNormalized } from './worldProjection';
import type { CSSProperties, ReactNode } from 'react';

interface Props {
  kind: 'geo' | 'image';
  width: number;
  height: number;
  /** Camera zoom: picks the line spacing. */
  zoom: number;
  /** Screen pixels per stage unit: keeps strokes and labels a constant on-screen size, which
   * camera zoom alone does not (the 1200-unit stage renders ~360 px wide on a phone). */
  pixelsPerStageUnit: number;
}

export function WorldGrid({ kind, ...rest }: Props) {
  return kind === 'geo' ? <EarthGrid {...rest} /> : <ImageGrid {...rest} />;
}

function EarthGrid({ width, height, zoom, pixelsPerStageUnit }: Omit<Props, 'kind'>) {
  const step = zoom >= 6 ? 5 : zoom >= 2.5 ? 10 : 30;
  const lines: ReactNode[] = [];
  for (let longitude = -180 + step; longitude < 180; longitude += step) {
    const points: string[] = [];
    for (let latitude = -90; latitude <= 90; latitude += 3) {
      const [x, y] = equalEarthNormalized(longitude, latitude);
      points.push(`${x * width},${y * height}`);
    }
    lines.push(<polyline key={`lon-${longitude}`} points={points.join(' ')} />);
    const [labelX, labelY] = equalEarthNormalized(longitude, 0);
    lines.push(<text key={`lon-label-${longitude}`} x={labelX * width} y={labelY * height - 4 / pixelsPerStageUnit}>{longitude}°</text>);
  }
  for (let latitude = -60; latitude <= 60; latitude += step) {
    if (latitude === 0) continue;
    const points: string[] = [];
    for (let longitude = -180; longitude <= 180; longitude += 3) {
      const [x, y] = equalEarthNormalized(longitude, latitude);
      points.push(`${x * width},${y * height}`);
    }
    lines.push(<polyline key={`lat-${latitude}`} points={points.join(' ')} />);
    const [labelX, labelY] = equalEarthNormalized(-168, latitude);
    lines.push(<text key={`lat-label-${latitude}`} x={labelX * width} y={labelY * height}>{latitude}°</text>);
  }
  return <g className="wv-coordinate-grid" style={{ '--wv-grid-scale': pixelsPerStageUnit } as CSSProperties}>{lines}</g>;
}

function ImageGrid({ width, height, zoom, pixelsPerStageUnit }: Omit<Props, 'kind'>) {
  const step = zoom >= 6 ? 0.02 : zoom >= 2.5 ? 0.05 : 0.1;
  const lines: ReactNode[] = [];
  for (let value = step; value < 1; value += step) {
    const rounded = Number(value.toFixed(3));
    lines.push(<line key={`x-${rounded}`} x1={rounded * width} y1={0} x2={rounded * width} y2={height} />);
    lines.push(<line key={`y-${rounded}`} x1={0} y1={rounded * height} x2={width} y2={rounded * height} />);
    lines.push(<text key={`xl-${rounded}`} x={rounded * width} y={14 / pixelsPerStageUnit}>{rounded}</text>);
    lines.push(<text key={`yl-${rounded}`} x={4 / pixelsPerStageUnit} y={rounded * height}>{rounded}</text>);
  }
  return <g className="wv-coordinate-grid" style={{ '--wv-grid-scale': pixelsPerStageUnit } as CSSProperties}>{lines}</g>;
}

import { BatteryMedium, Cpu, HardDrive, type LucideIcon, MemoryStick } from "lucide-react";
import { useEffect, useState } from "react";
import type { Reading } from "../bindings/Reading";
import type { UiError } from "../bindings/UiError";
import { bytes, duration } from "../shared/format";
import { api, toError } from "../shared/ipc";
import { ErrorBox, FillBar, PageHead } from "../shared/ui";

const KEEP = 60;

function Gauge(props: {
  title: string;
  icon: LucideIcon;
  low?: boolean;
  value: number;
  text: string;
  note?: string;
  history?: number[];
}) {
  const v = Math.max(0, Math.min(100, props.value));
  const x = (i: number, n: number) => ((KEEP - n + i) / (KEEP - 1)) * 100;
  const h = props.history ?? [];
  const points = h.map((y, i) => `${x(i, h.length)},${30 - y * 0.29}`).join(" ");
  const critical = props.low ? v < 15 : v > 90;
  return (
    <section className="gauge" aria-label={`${props.title}: ${props.text}`}>
      <h2>
        <props.icon size={15} strokeWidth={1.8} aria-hidden /> {props.title}
      </h2>
      <strong>{props.text}</strong>
      <FillBar
        total={100}
        parts={[
          {
            label: props.title,
            value: v,
            tone: critical ? "bad" : props.low ? "good" : "",
          },
        ]}
      />
      {points && (
        <svg className="chart" viewBox="0 0 100 30" preserveAspectRatio="none" aria-hidden>
          <polygon points={`${x(0, h.length)},30 ${points} 100,30`} />
          <polyline points={points} />
        </svg>
      )}
      <p className="muted small">{props.note}</p>
    </section>
  );
}

export function MonitorPage() {
  const [r, setR] = useState<Reading | null>(null);
  const [cpu, setCpu] = useState<number[]>([]);
  const [memory, setMemory] = useState<number[]>([]);
  const [error, setError] = useState<UiError | null>(null);
  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    const next = async () => {
      try {
        const x = await api.monitorRead();
        if (!live) return;
        setR(x);
        setError(null);
        setCpu((h) => [...h.slice(1 - KEEP), x.cpu]);
        setMemory((h) => [...h.slice(1 - KEEP), (x.memory_used / x.memory_total) * 100]);
      } catch (e) {
        if (live) setError(toError(e));
      }
      if (live) timer = setTimeout(() => void next(), 2000);
    };
    void next();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, []);
  return (
    <main className="page">
      <PageHead title="Monitor" note={r ? `This Mac has been on for ${duration(r.uptime)}.` : ""} />
      {error && <ErrorBox error={error} />}
      {r && (
        <>
          <div className="gauges">
            <Gauge
              icon={Cpu}
              title="CPU"
              value={r.cpu}
              text={`${Math.round(r.cpu)}%`}
              note={`${r.cores.length} cores`}
              history={cpu}
            />
            <Gauge
              icon={MemoryStick}
              title="Memory"
              value={(r.memory_used / r.memory_total) * 100}
              text={bytes(r.memory_used)}
              note={`of ${bytes(r.memory_total)} · ${bytes(r.swap_used)} swap. macOS uses spare memory on purpose.`}
              history={memory}
            />
            <Gauge
              icon={HardDrive}
              title="Disk"
              value={(1 - r.disk_free / r.disk_total) * 100}
              text={`${bytes(r.disk_free)} free`}
              note={`of ${bytes(r.disk_total)}`}
            />
            {r.battery && (
              <Gauge
                icon={BatteryMedium}
                low
                title="Battery"
                value={r.battery.percent}
                text={`${Math.round(r.battery.percent)}%`}
                note={[
                  r.battery.charging ? "Charging" : "On battery",
                  r.battery.minutes_left && `${duration(r.battery.minutes_left * 60)} left`,
                  `health ${Math.round(r.battery.health)}%`,
                  r.battery.cycles !== null && `${r.battery.cycles} cycles`,
                ]
                  .filter(Boolean)
                  .join(" · ")}
              />
            )}
          </div>
          <h2>Busiest processes</h2>
          <table>
            <thead>
              <tr>
                <th scope="col">Name</th>
                <th scope="col" className="num">
                  CPU
                </th>
                <th scope="col" className="num">
                  Memory
                </th>
                <th scope="col" className="num">
                  ID
                </th>
              </tr>
            </thead>
            <tbody>
              {r.processes.map((p) => (
                <tr key={p.pid}>
                  <td>{p.name}</td>
                  <td className="num">{p.cpu.toFixed(1)}%</td>
                  <td className="num">{bytes(p.memory)}</td>
                  <td className="num muted">{p.pid}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </main>
  );
}

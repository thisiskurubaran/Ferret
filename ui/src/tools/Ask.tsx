import { MessageCircleQuestion } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Answer } from "../bindings/Answer";
import { reveal } from "../manager/state";
import { baseName, parentOf } from "../shared/format";
import { useTask } from "../shared/hooks";
import { api, on } from "../shared/ipc";
import { attempt, useAiReady, useApp } from "../shared/store";
import { Empty, ErrorBox, PageHead } from "../shared/ui";

export function AskPage() {
  const ready = useAiReady();
  const model = useApp((s) => s.ai?.chat);
  const [question, setQuestion] = useState("");
  const [text, setText] = useState("");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const { run, running, error, cancel } = useTask();
  const current = useRef("");
  useEffect(() => on("answer-part", (p) => p.task === current.current && setText((t) => t + p.text)), []);
  if (!ready)
    return (
      <main className="page">
        <PageHead title="Ask" />
        <Empty title="No local model is ready" icon={MessageCircleQuestion}>
          <button onClick={() => useApp.getState().go("settings")}>Set Up Local AI</button>
        </Empty>
      </main>
    );
  const ask = async () => {
    setText("");
    setAnswer(null);
    const a = await run("ask", (id) => {
      current.current = id;
      return api.aiAsk(question, id);
    });
    if (a) setAnswer(a);
  };
  return (
    <main className="page">
      <PageHead
        title="Ask"
        note={`Answers come from ${model ?? "a model"} on this Mac, using files in your search folders.`}
      />
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          void ask();
        }}
      >
        <input
          autoFocus
          className="grow big"
          aria-label="Question"
          placeholder="What did the lease say about pets?"
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
        />
        {running ? (
          <button type="button" onClick={cancel}>
            Stop
          </button>
        ) : (
          <button className="primary" disabled={!question.trim()}>
            Ask
          </button>
        )}
      </form>
      {error && <ErrorBox error={error} />}
      {running && !text && <p className="muted">Reading your files…</p>}
      {(answer?.text ?? text) && (
        <div className="answer" aria-live="polite" aria-busy={running}>
          {answer?.text ?? text}
        </div>
      )}
      {answer && answer.sources.length > 0 && (
        <>
          <h2>Sources</h2>
          <ol className="cards">
            {answer.sources.map((s) => (
              <li key={s.number} className="row">
                <span className="muted">[{s.number}]</span>
                <div className="grow">
                  <button className="link" onClick={() => void attempt(api.openPaths([s.path]))}>
                    {baseName(s.path)}
                  </button>
                  <div className="muted small ellipsis">{parentOf(s.path)}</div>
                  <div className="small">{s.excerpt}</div>
                </div>
                <button onClick={() => reveal([s.path])}>Show</button>
              </li>
            ))}
          </ol>
          <p className="muted">A model can be wrong. Check the sources before you rely on an answer.</p>
        </>
      )}
    </main>
  );
}

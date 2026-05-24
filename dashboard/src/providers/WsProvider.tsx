import { createContext, useContext, useEffect, useRef, ReactNode } from 'react'
import { useShrikeStore } from '../stores/useShrikeStore'
import type { WsMessage } from '../types/ws'

const WS_URL = import.meta.env.VITE_WS_URL ?? 'ws://127.0.0.1:9001'
const RECONNECT_DELAY_MS = 2_000

interface WsContextValue {
  send: (msg: string) => void
}

const WsContext = createContext<WsContextValue>({ send: () => {} })

export function WsProvider({ children }: { children: ReactNode }) {
  const ws    = useRef<WebSocket | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)

  const { setWsConnected, handleBlockUpdate, handleSpread, handleTrade, handleStatus } = useShrikeStore()

  function connect() {
    const socket = new WebSocket(WS_URL)
    ws.current   = socket

    socket.onopen = () => {
      setWsConnected(true)
      if (timer.current) clearTimeout(timer.current)
    }

    socket.onmessage = (e: MessageEvent<string>) => {
      try {
        const msg = JSON.parse(e.data) as WsMessage
        switch (msg.type) {
          case 'block':  handleBlockUpdate(msg); break
          case 'spread': handleSpread(msg);      break
          case 'trade':  handleTrade(msg);       break
          case 'status': handleStatus(msg);      break
        }
      } catch {
        // ignore malformed messages
      }
    }

    socket.onclose = () => {
      setWsConnected(false)
      timer.current = setTimeout(connect, RECONNECT_DELAY_MS)
    }

    socket.onerror = () => {
      socket.close()
    }
  }

  useEffect(() => {
    connect()
    return () => {
      ws.current?.close()
      if (timer.current) clearTimeout(timer.current)
    }
  }, []) // eslint-disable-line

  const send = (msg: string) => ws.current?.readyState === WebSocket.OPEN && ws.current.send(msg)

  return <WsContext.Provider value={{ send }}>{children}</WsContext.Provider>
}

export const useWs = () => useContext(WsContext)

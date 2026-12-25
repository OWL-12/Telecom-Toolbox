import { render, screen, fireEvent } from '@testing-library/react'
import { expect, test } from 'vitest'
import { App } from './App'

test('shows offline status and exposes build information locally', () => {
  render(<App />)
  expect(screen.getByText('离线模式')).toBeTruthy()
  const about = screen.getByText('关于 Telecom Toolbox')
  fireEvent.click(about)
  expect(about.closest('details')?.open).toBe(true)
  expect(screen.getByText(/^版本 /)).toBeTruthy()
})

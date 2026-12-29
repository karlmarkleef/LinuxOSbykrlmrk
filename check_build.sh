#!/bin/bash
ps aux | grep -E "make|cc1|gcc" | grep -v grep | head -20